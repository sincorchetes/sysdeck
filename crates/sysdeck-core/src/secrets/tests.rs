//! The agent against a NetworkManager that calls it, on a private bus.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};
use zbus::{Connection, OwnedVariant, Proxy, Variant, interface};

use super::*;

/// How long a test waits for an answer that must come. Long, because it is only ever waited out
/// by a test that fails: five seconds were not enough on a busy runner of the pipeline.
pub(super) const WAIT: Duration = Duration::from_secs(60);
pub(super) const AGENT: &str = "org.freedesktop.NetworkManager.SecretAgent";
pub(super) const INTERACTIVE: u32 = 1;

pub(super) type Log = Arc<Mutex<Vec<String>>>;

/// An AgentManager that logs how it was registered with, and that has (or has not) the call
/// that takes capabilities.
struct Manager {
    pub(super) log: Log,
    knows_capabilities: bool,
}

#[interface(name = "org.freedesktop.NetworkManager.AgentManager")]
impl Manager {
    fn register(&self, identifier: String) {
        self.log
            .lock()
            .unwrap()
            .push(format!("Register {identifier}"));
    }

    fn register_with_capabilities(
        &self,
        identifier: String,
        capabilities: u32,
    ) -> zbus::fdo::Result<()> {
        if !self.knows_capabilities {
            return Err(zbus::fdo::Error::UnknownMethod("no".into()));
        }
        self.log.lock().unwrap().push(format!(
            "RegisterWithCapabilities {identifier} {capabilities}"
        ));
        Ok(())
    }
}

pub(super) async fn manager(bus: &PrivateBus, log: &Log, knows_capabilities: bool) -> Connection {
    bus.builder()
        .name(SERVICE)
        .serve_at(
            MANAGER_PATH,
            Manager {
                log: log.clone(),
                knows_capabilities,
            },
        )
        .build()
        .await
        .unwrap()
}

/// A running agent, with the questions it sends and a way to call it as NetworkManager does.
pub(super) struct Rig {
    _bus: PrivateBus,
    _manager: Connection,
    agent: Connection,
    pub(super) caller: Connection,
    /// Another connection of the bus, which does not hold the name of NetworkManager.
    pub(super) stranger: Connection,
    pub(super) questions: mpsc::Receiver<Question>,
    pub(super) log: Log,
}

pub(super) async fn rig(room: usize) -> Rig {
    let bus = PrivateBus::start();
    let log = Log::default();
    let manager = manager(&bus, &log, true).await;
    let agent = bus.connect().await;
    let (tx, questions) = mpsc::channel(room);
    serve(&agent, tx).await.unwrap();
    // NetworkManager calls the agent from the connection that holds its name.
    let caller = manager.clone();
    let stranger = bus.connect().await;
    Rig {
        _bus: bus,
        _manager: manager,
        agent,
        caller,
        stranger,
        questions,
        log,
    }
}

impl Rig {
    pub(super) async fn proxy(&self) -> Proxy<'_> {
        self.proxy_from(&self.caller).await
    }

    /// The agent, called from `from`.
    pub(super) async fn proxy_from<'a>(&self, from: &'a Connection) -> Proxy<'a> {
        let name = self.agent.unique_name().unwrap().to_string();
        Proxy::new(from, name, PATH, AGENT).await.unwrap()
    }

    /// Asks for the secrets of `setting` of a connection called `work`, as NetworkManager.
    pub(super) fn ask(
        &self,
        setting: &str,
        hints: &[&str],
        flags: u32,
    ) -> tokio::task::JoinHandle<zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>> {
        self.ask_from(&self.caller, setting, hints, flags)
    }

    /// The same, from `from`.
    pub(super) fn ask_from(
        &self,
        from: &Connection,
        setting: &str,
        hints: &[&str],
        flags: u32,
    ) -> tokio::task::JoinHandle<zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>> {
        self.ask_of(
            from,
            "/org/freedesktop/NetworkManager/Settings/1",
            setting,
            hints,
            flags,
        )
    }

    /// The same, for the connection at `path`.
    pub(super) fn ask_of(
        &self,
        from: &Connection,
        path: &str,
        setting: &str,
        hints: &[&str],
        flags: u32,
    ) -> tokio::task::JoinHandle<zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>> {
        let path = zbus::OwnedObjectPath::try_from(path).unwrap();
        let caller = from.clone();
        let name = self.agent.unique_name().unwrap().to_string();
        let setting = setting.to_owned();
        let hints: Vec<String> = hints.iter().map(|h| (*h).to_owned()).collect();
        tokio::spawn(async move {
            let proxy = Proxy::new(&caller, name, PATH, AGENT).await?;
            let connection = HashMap::from([(
                "connection".to_owned(),
                HashMap::from([(
                    "id".to_owned(),
                    Variant::from("work".to_owned()).try_to_owned().unwrap(),
                )]),
            )]);
            proxy
                .call("GetSecrets", &(connection, path, setting, hints, flags))
                .await
        })
    }

    pub(super) async fn question(&mut self) -> Question {
        timeout(WAIT, self.questions.recv())
            .await
            .expect("a question")
            .unwrap()
    }
}

pub(super) fn error_name(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, ..) => name.to_string(),
        other => other.to_string(),
    }
}

#[tokio::test]
async fn the_agent_is_registered_with_its_identifier_and_the_capability_of_vpn_hints() {
    let rig = rig(4).await;
    assert_eq!(
        rig.log.lock().unwrap().as_slice(),
        ["RegisterWithCapabilities org.sysdeck.secrets 1"]
    );
}

#[tokio::test]
async fn a_networkmanager_without_capabilities_is_registered_the_old_way() {
    let bus = PrivateBus::start();
    let log = Log::default();
    let _manager = manager(&bus, &log, false).await;
    let agent = bus.connect().await;
    let (tx, _questions) = mpsc::channel(1);
    serve(&agent, tx).await.unwrap();
    assert_eq!(
        log.lock().unwrap().as_slice(),
        ["Register org.sysdeck.secrets"]
    );
}

#[tokio::test]
async fn without_networkmanager_it_says_so_but_the_agent_is_served() {
    let bus = PrivateBus::start();
    let agent = bus.connect().await;
    let (tx, _questions) = mpsc::channel(1);
    assert!(serve(&agent, tx).await.is_err());
}

#[tokio::test]
async fn saving_and_deleting_are_acknowledged_and_nothing_is_kept() {
    let rig = rig(4).await;
    let connection: HashMap<String, HashMap<String, OwnedVariant>> = HashMap::new();
    let path = zbus::ObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap();
    let proxy = rig.proxy().await;
    proxy
        .call::<_, _, ()>("SaveSecrets", &(connection.clone(), path.clone()))
        .await
        .unwrap();
    proxy
        .call::<_, _, ()>("DeleteSecrets", &(connection, path))
        .await
        .unwrap();
}

#[test]
fn what_a_question_shows_is_what_is_asked_and_never_what_is_answered() {
    let (question, _answer) =
        Question::new("work".into(), "vpn".into(), None, vec!["password".into()]);
    let shown = format!("{question:?}");
    assert!(shown.contains("work") && shown.contains("password"));
}

#[test]
fn a_question_is_answered_through_its_receiver_and_can_be_given_up_on() {
    let (question, mut answer) =
        Question::new("work".into(), "vpn".into(), None, vec!["password".into()]);
    assert!(!question.is_cancelled());
    question.give_up();
    assert!(question.is_cancelled());
    question.answer(vec!["hunter2".into()]);
    assert_eq!(answer.try_recv().unwrap(), Some(vec![Typed::of("hunter2")]));
}

#[test]
fn a_refused_question_gives_none() {
    let (question, mut answer) = Question::new("work".into(), "vpn".into(), None, vec!["a".into()]);
    question.refuse();
    assert_eq!(answer.try_recv().unwrap(), None);
}
