//! What logind is asked. It asks polkit itself before it acts, so nothing here is privileged;
//! the interactive flag lets the agent of the TUI (or of the window manager) ask for a password.

use std::{future::Future, time::Duration};

use zbus::{Connection, OwnedObjectPath, Proxy};

use crate::model::Choice;

const LOGIN: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
/// A polkit question can take a while to be answered; past this the answer is no.
const PATIENCE: Duration = Duration::from_secs(60);

pub trait Logind: Clone + Send + Sync + 'static {
    /// Whether the machine can do it now. Locking and logging out need nothing of it.
    fn can(&self, choice: Choice) -> impl Future<Output = bool> + Send;
    fn run(&self, choice: Choice) -> impl Future<Output = Result<(), String>> + Send;
}

/// The real logind, on the system bus, or on the bus at an address (the tests').
#[derive(Clone, Default)]
pub struct System {
    address: Option<String>,
}

impl System {
    #[cfg(test)]
    pub fn at(address: &str) -> Self {
        Self {
            address: Some(address.to_owned()),
        }
    }

    async fn connect(&self) -> zbus::Result<Connection> {
        match &self.address {
            None => Connection::system().await,
            Some(address) => {
                zbus::connection::Builder::address(address.as_str())
                    .build()
                    .await
            }
        }
    }
}

impl Logind for System {
    async fn can(&self, choice: Choice) -> bool {
        let Some(method) = can_method(choice) else {
            return true;
        };
        let answer = async {
            let bus = self.connect().await?;
            let manager = manager(&bus).await?;
            manager.call::<_, _, String>(method, &()).await
        };
        // "na" and "no" hide it; "challenge" means a password will be asked, which is fine.
        matches!(answer.await.as_deref(), Ok("yes" | "challenge"))
    }

    async fn run(&self, choice: Choice) -> Result<(), String> {
        let work = async {
            let bus = self.connect().await?;
            act(&bus, choice).await
        };
        match tokio::time::timeout(PATIENCE, work).await {
            Ok(done) => done.map_err(|error| error.to_string()),
            Err(_) => Err("logind did not answer".to_owned()),
        }
    }
}

/// The question logind answers about each choice that depends on the machine.
pub fn can_method(choice: Choice) -> Option<&'static str> {
    match choice {
        Choice::Suspend => Some("CanSuspend"),
        Choice::Hibernate => Some("CanHibernate"),
        Choice::Reboot => Some("CanReboot"),
        Choice::PowerOff => Some("CanPowerOff"),
        Choice::Lock | Choice::LogOut => None,
    }
}

/// The method of the manager that does it, for the choices that are the machine's.
pub fn machine_method(choice: Choice) -> Option<&'static str> {
    match choice {
        Choice::Suspend => Some("Suspend"),
        Choice::Hibernate => Some("Hibernate"),
        Choice::Reboot => Some("Reboot"),
        Choice::PowerOff => Some("PowerOff"),
        Choice::Lock | Choice::LogOut => None,
    }
}

async fn manager(bus: &Connection) -> zbus::Result<Proxy<'_>> {
    Proxy::new(bus, LOGIN, MANAGER_PATH, MANAGER).await
}

async fn act(bus: &Connection, choice: Choice) -> zbus::Result<()> {
    let manager = manager(bus).await?;
    if let Some(method) = machine_method(choice) {
        // `true`: logind may ask for authorization instead of refusing.
        manager.call_method(method, &(true,)).await?;
        return Ok(());
    }
    let path: OwnedObjectPath = manager.call("GetSession", &("auto",)).await?;
    let session = Proxy::new(bus, LOGIN, path, SESSION).await?;
    let method = if choice == Choice::Lock {
        "Lock"
    } else {
        "Terminate"
    };
    session.call_method(method, &()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use sysdeck_testutil::PrivateBus;
    use zbus::interface;

    use super::*;

    type Calls = Arc<Mutex<Vec<String>>>;

    struct Manager(Calls);

    #[interface(name = "org.freedesktop.login1.Manager")]
    impl Manager {
        fn can_suspend(&self) -> String {
            "yes".to_owned()
        }

        fn can_hibernate(&self) -> String {
            "na".to_owned()
        }

        fn can_reboot(&self) -> String {
            "challenge".to_owned()
        }

        fn can_power_off(&self) -> String {
            "no".to_owned()
        }

        fn suspend(&self, interactive: bool) {
            self.0
                .lock()
                .unwrap()
                .push(format!("Suspend {interactive}"));
        }

        fn hibernate(&self, interactive: bool) {
            self.0
                .lock()
                .unwrap()
                .push(format!("Hibernate {interactive}"));
        }

        fn reboot(&self, interactive: bool) {
            self.0.lock().unwrap().push(format!("Reboot {interactive}"));
        }

        fn power_off(&self, interactive: bool) {
            self.0
                .lock()
                .unwrap()
                .push(format!("PowerOff {interactive}"));
        }

        fn get_session(&self, id: String) -> zbus::fdo::Result<OwnedObjectPath> {
            self.0.lock().unwrap().push(format!("GetSession {id}"));
            Ok(OwnedObjectPath::try_from("/org/freedesktop/login1/session/auto").unwrap())
        }
    }

    struct Session(Calls);

    #[interface(name = "org.freedesktop.login1.Session")]
    impl Session {
        fn lock(&self) {
            self.0.lock().unwrap().push("Lock".to_owned());
        }

        fn terminate(&self) {
            self.0.lock().unwrap().push("Terminate".to_owned());
        }
    }

    /// A logind on a private bus that remembers what it was asked.
    async fn logind() -> (System, Calls, zbus::Connection, PrivateBus) {
        let bus = PrivateBus::start();
        let calls = Calls::default();
        let server = bus.connect().await;
        let objects = server.object_server();
        objects
            .at(MANAGER_PATH, Manager(calls.clone()))
            .await
            .unwrap();
        objects
            .at(
                "/org/freedesktop/login1/session/auto",
                Session(calls.clone()),
            )
            .await
            .unwrap();
        server.request_name(LOGIN).await.unwrap();
        (System::at(bus.address()), calls, server, bus)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_machine_says_what_it_can_do() {
        let (system, _, _server, _bus) = logind().await;
        let can: Vec<bool> = {
            let mut answers = Vec::new();
            for choice in Choice::ALL {
                answers.push(system.can(choice).await);
            }
            answers
        };
        // Lock and log out need nothing; suspend yes, hibernate na, reboot challenge, off no.
        assert_eq!(can, [true, true, true, false, true, false]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_the_machine_cannot_reach_is_not_offered() {
        let nowhere = System::at("unix:path=/nonexistent/bus");
        for choice in [
            Choice::Suspend,
            Choice::Hibernate,
            Choice::Reboot,
            Choice::PowerOff,
        ] {
            assert!(!nowhere.can(choice).await, "{choice:?}");
            assert!(nowhere.run(choice).await.is_err(), "{choice:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_choice_asks_logind_for_what_it_is_and_lets_it_ask_polkit() {
        let (system, calls, _server, _bus) = logind().await;
        for choice in Choice::ALL {
            system.run(choice).await.unwrap();
        }
        let calls = calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            [
                "GetSession auto",
                "Lock",
                "GetSession auto",
                "Terminate",
                "Suspend true",
                "Hibernate true",
                "Reboot true",
                "PowerOff true",
            ]
        );
    }

    #[test]
    fn every_choice_is_the_machines_or_the_sessions_and_never_both() {
        for choice in Choice::ALL {
            let machine = machine_method(choice).is_some();
            assert_eq!(can_method(choice).is_some(), machine, "{choice:?}");
        }
    }

    #[test]
    fn the_names_are_those_of_logind() {
        assert_eq!(machine_method(Choice::PowerOff), Some("PowerOff"));
        assert_eq!(can_method(Choice::PowerOff), Some("CanPowerOff"));
        assert_eq!(machine_method(Choice::Hibernate), Some("Hibernate"));
        assert_eq!(can_method(Choice::Suspend), Some("CanSuspend"));
        assert_eq!(machine_method(Choice::Reboot), Some("Reboot"));
    }
}
