use std::time::Duration;

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;
use crate::{
    fake::{Fake, HOME, WORK, WORK_ACTIVE},
    model::VpnState,
};

const LONG: Duration = Duration::from_secs(60);
const WAIT: Duration = Duration::from_secs(5);

/// A job watching the fake, with the channel it takes commands from and the one it
/// reports on.
struct Watching {
    commands: mpsc::Sender<Command>,
    updates: mpsc::Receiver<Update>,
}

impl Watching {
    async fn start(fake: &Fake, refresh: Duration) -> Self {
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, updates) = mpsc::channel(32);
        let nm = NetworkManager::new(fake.bus.connect().await);
        tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), refresh));
        Self { commands, updates }
    }

    async fn next(&mut self) -> Message {
        let update = timeout(WAIT, self.updates.recv())
            .await
            .expect("a message")
            .unwrap();
        *update.message.downcast::<Message>().unwrap()
    }

    /// The next result of a command, skipping the readings.
    async fn done(&mut self) -> Result<(), String> {
        loop {
            if let Message::Done(result) = self.next().await {
                return result;
            }
        }
    }

    /// The next reading that has `wanted` in it, skipping the ones before.
    async fn snapshot_where(&mut self, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        loop {
            if let Message::Snapshot(Ok(snapshot)) = self.next().await
                && wanted(&snapshot)
            {
                return snapshot;
            }
        }
    }
}

fn connected(snapshot: &Snapshot) -> bool {
    snapshot.vpns.iter().any(|v| v.state == VpnState::Connected)
}

#[tokio::test]
async fn the_first_thing_it_says_is_the_state() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    let Message::Snapshot(Ok(snapshot)) = job.next().await else {
        panic!("expected a reading");
    };
    assert_eq!(snapshot.vpns.len(), 2);
}

#[tokio::test]
async fn without_networkmanager_it_says_so() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let (_commands, command_rx) = mpsc::channel(8);
    let (tx, mut updates) = mpsc::channel(8);
    let nm = NetworkManager::new(bus.connect().await);
    tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), LONG));
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    let message = update.message.downcast::<Message>().unwrap();
    assert!(matches!(
        *message,
        Message::Snapshot(Err(Failure::Unavailable))
    ));
}

#[tokio::test]
async fn a_change_made_by_someone_else_is_read_again() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(connected).await;
    let outsider = NetworkManager::new(fake.bus.connect().await);
    let down = Command::Disconnect {
        active: WORK_ACTIVE.into(),
    };
    outsider.run(&down).await.unwrap();
    job.snapshot_where(|s| !connected(s)).await;
}

#[tokio::test]
async fn a_command_is_carried_out_and_its_result_reported() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.snapshot_where(connected).await;
    job.commands
        .send(Command::Connect {
            profile: HOME.into(),
        })
        .await
        .unwrap();
    assert_eq!(job.done().await, Ok(()));
    assert!(fake.log().contains(&format!("Activate {HOME} / /")));
}

#[tokio::test]
async fn a_command_that_fails_reports_the_reason() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands
        .send(Command::Delete {
            profile: "/org/bluez/hci0".into(),
            uuid: "uuid-home".into(),
        })
        .await
        .unwrap();
    assert!(
        job.done()
            .await
            .unwrap_err()
            .contains("not a NetworkManager object")
    );
}

#[tokio::test]
async fn the_ip_settings_of_a_profile_are_read_and_sent_as_such() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands
        .send(Command::Load {
            profile: WORK.into(),
        })
        .await
        .unwrap();
    loop {
        if let Message::Loaded(result) = job.next().await {
            assert_eq!(result, Ok(Box::default()));
            return;
        }
    }
}

#[tokio::test]
async fn settings_that_cannot_be_read_are_sent_as_a_failed_reading() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands
        .send(Command::Load {
            profile: "/org/bluez/hci0".into(),
        })
        .await
        .unwrap();
    loop {
        if let Message::Loaded(result) = job.next().await {
            assert!(result.is_err());
            return;
        }
    }
}

#[tokio::test]
async fn the_state_is_read_again_by_itself_after_the_refresh_time() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, Duration::from_millis(50)).await;
    for _ in 0..3 {
        assert!(matches!(job.next().await, Message::Snapshot(Ok(_))));
    }
}

#[tokio::test]
async fn the_job_ends_when_the_panel_is_gone() {
    let fake = Fake::start().await;
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, _updates) = mpsc::channel(32);
    let nm = NetworkManager::new(fake.bus.connect().await);
    let task = tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), LONG));
    drop(commands);
    timeout(WAIT, task).await.expect("the job ends").unwrap();
}

mod agent {
    use std::collections::HashMap;

    use sysdeck_core::secrets;
    use zbus::{ObjectPath, OwnedVariant, Proxy, Variant};

    use super::*;

    /// Asks the job's agent for the secrets of `vpn`, as NetworkManager does.
    async fn ask(
        fake: &Fake,
        name: String,
    ) -> tokio::task::JoinHandle<zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>> {
        let caller = fake.bus.connect().await;
        tokio::spawn(async move {
            let proxy = Proxy::new(
                &caller,
                name,
                secrets::PATH,
                "org.freedesktop.NetworkManager.SecretAgent",
            )
            .await?;
            let connection = HashMap::from([(
                "connection".to_owned(),
                HashMap::from([(
                    "id".to_owned(),
                    Variant::from("work".to_owned()).try_to_owned().unwrap(),
                )]),
            )]);
            let path = ObjectPath::try_from(WORK).unwrap();
            proxy
                .call(
                    "GetSecrets",
                    &(connection, path, "vpn", vec!["password"], 1_u32),
                )
                .await
        })
    }

    #[tokio::test]
    async fn the_job_registers_the_agent_and_sends_what_networkmanager_asks_to_the_panel() {
        let fake = Fake::start().await;
        let (commands, command_rx) = mpsc::channel(8);
        let (tx, mut updates) = mpsc::channel(32);
        let connection = fake.bus.connect().await;
        let name = connection.unique_name().unwrap().to_string();
        let nm = NetworkManager::new(connection);
        tokio::spawn(watch(nm, command_rx, Outbox::new(ID, tx), LONG));
        let _keep = commands;
        let call = ask(&fake, name).await;
        let question = loop {
            let update = timeout(WAIT, updates.recv())
                .await
                .expect("a message")
                .unwrap();
            if let Message::Ask(question) = *update.message.downcast::<Message>().unwrap() {
                break question;
            }
        };
        assert_eq!(question.fields, ["password"]);
        question.answer(vec!["hunter2".into()]);
        let reply = call.await.unwrap().unwrap();
        let secrets =
            HashMap::<String, String>::try_from(reply["vpn"]["secrets"].try_clone().unwrap())
                .unwrap();
        assert_eq!(secrets["password"], "hunter2");
        assert!(
            fake.log()
                .contains(&"RegisterAgent org.sysdeck.secrets 1".to_owned()),
            "{:?}",
            fake.log()
        );
    }
}

#[tokio::test]
async fn a_file_that_cannot_be_used_is_sent_as_a_failed_import() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands
        .send(Command::Import {
            path: "/nonexistent/vpn.conf".into(),
            keep: false,
        })
        .await
        .unwrap();
    loop {
        if let Message::Imported(result) = job.next().await {
            assert!(result.is_err());
            return;
        }
    }
}

mod adding;
