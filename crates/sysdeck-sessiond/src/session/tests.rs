use std::{
    fs::File,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, interface};

use super::*;

mod follows;
mod recheck;

#[derive(Default)]
struct Machine {
    on_battery: bool,
    lid_closed: bool,
    can: &'static str,
    lock_result: &'static str,
    percentage: f64,
    charge_reads: usize,
    plug_on_notice: bool,
    calls: Vec<String>,
}

type Shared = Arc<Mutex<Machine>>;

struct Logind(Shared);

#[interface(name = "org.freedesktop.login1.Manager")]
impl Logind {
    fn inhibit(&self, what: String, _who: String, _why: String, mode: String) -> OwnedFd {
        self.0
            .lock()
            .unwrap()
            .calls
            .push(format!("Inhibit {what} {mode}"));
        OwnedFd::from(std::os::fd::OwnedFd::from(File::open("/dev/null").unwrap()))
    }

    fn can_suspend(&self) -> String {
        self.0.lock().unwrap().can.to_owned()
    }

    fn suspend(&self, interactive: bool) {
        self.0
            .lock()
            .unwrap()
            .calls
            .push(format!("Suspend {interactive}"));
    }

    fn get_session(&self, id: String) -> zbus::fdo::Result<OwnedObjectPath> {
        match id.as_str() {
            "auto" => Ok(OwnedObjectPath::try_from(SESSION_PATH).unwrap()),
            _ => Err(zbus::fdo::Error::Failed("no such session".to_owned())),
        }
    }

    #[zbus(property)]
    fn docked(&self) -> bool {
        false
    }
}

struct UPower(Shared);

#[interface(name = "org.freedesktop.UPower")]
impl UPower {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.0.lock().unwrap().on_battery
    }

    #[zbus(property)]
    fn lid_is_closed(&self) -> bool {
        self.0.lock().unwrap().lid_closed
    }
}

struct Battery(Shared);

#[interface(name = "org.freedesktop.UPower.Device")]
impl Battery {
    #[zbus(property)]
    fn is_present(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        let mut machine = self.0.lock().unwrap();
        machine.charge_reads += 1;
        machine.percentage
    }
}

const SESSION_PATH: &str = "/org/freedesktop/login1/session/auto";

/// The session of logind, which locks when asked, or says why it cannot.
struct LoginSession(Shared);

#[interface(name = "org.freedesktop.login1.Session")]
impl LoginSession {
    fn lock(&self) -> zbus::fdo::Result<()> {
        let mut machine = self.0.lock().unwrap();
        machine.calls.push("Lock".to_owned());
        match machine.lock_result {
            "done" => Ok(()),
            why => Err(zbus::fdo::Error::Failed(why.to_owned())),
        }
    }

    #[zbus(property)]
    fn locked_hint(&self) -> bool {
        true
    }
}

/// A machine on battery, its lid open, with logind, UPower and systemd on one private bus.
async fn fake() -> (Session, Shared, Connection, PrivateBus) {
    let bus = PrivateBus::start();
    let machine: Shared = Arc::new(Mutex::new(Machine {
        on_battery: true,
        can: "yes",
        lock_result: "done",
        percentage: 60.0,
        ..Machine::default()
    }));
    let server = bus.connect().await;
    let objects = server.object_server();
    objects
        .at(LOGIN_PATH, Logind(machine.clone()))
        .await
        .unwrap();
    objects
        .at(UPOWER_PATH, UPower(machine.clone()))
        .await
        .unwrap();
    objects
        .at(BATTERY_PATH, Battery(machine.clone()))
        .await
        .unwrap();
    objects
        .at(SESSION_PATH, LoginSession(machine.clone()))
        .await
        .unwrap();
    for name in [LOGIN, UPOWER] {
        server.request_name(name).await.unwrap();
    }
    let session = Session::new(bus.connect().await, bus.connect().await);
    (session, machine, server, bus)
}

fn suspend_on_lid() -> SessionPower {
    let mut power = SessionPower::default();
    power.battery.lid = Some("suspend".to_owned());
    power
}

fn calls(machine: &Shared) -> Vec<String> {
    machine.lock().unwrap().calls.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lid_is_held_once_and_closing_it_suspends() {
    let (mut session, machine, _server, _bus) = fake().await;

    session.look(&suspend_on_lid()).await.unwrap();
    machine.lock().unwrap().lid_closed = true;
    session.look(&suspend_on_lid()).await.unwrap();

    assert!(session.holds_lid());
    assert_eq!(
        calls(&machine),
        ["Inhibit handle-lid-switch block", "Suspend false"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lid_is_given_back_when_nothing_is_chosen_for_the_supply() {
    let (mut session, machine, _server, _bus) = fake().await;

    session.look(&suspend_on_lid()).await.unwrap();
    machine.lock().unwrap().on_battery = false;
    session.look(&suspend_on_lid()).await.unwrap();

    assert!(!session.holds_lid());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_logind_cannot_do_without_asking_is_not_asked_for() {
    let (mut session, machine, _server, _bus) = fake().await;
    machine.lock().unwrap().can = "challenge";

    session.look(&suspend_on_lid()).await.unwrap();
    machine.lock().unwrap().lid_closed = true;
    let refused = session.look(&suspend_on_lid()).await;

    assert!(refused.is_err());
    assert!(!calls(&machine).iter().any(|c| c.starts_with("Suspend")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screen_is_locked_before_sleeping_and_the_next_sleep_waits_again() {
    let (mut session, machine, _server, _bus) = fake().await;
    session.delay_sleep().await.unwrap();

    session.sleeping(true).await.unwrap();
    assert!(!session.delays_sleep());
    session.sleeping(false).await.unwrap();

    assert!(session.delays_sleep());
    assert_eq!(
        calls(&machine),
        ["Inhibit sleep delay", "Lock", "Inhibit sleep delay"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_that_fails_is_told_and_the_machine_still_sleeps() {
    let (mut session, machine, _server, _bus) = fake().await;
    machine.lock().unwrap().lock_result = "failed";
    session.delay_sleep().await.unwrap();

    let result = session.sleeping(true).await;

    assert!(result.is_err());
    assert!(!session.delays_sleep());
}

#[tokio::test(flavor = "multi_thread")]
async fn idleness_locks_or_acts_as_the_step_says() {
    let (mut session, machine, _server, _bus) = fake().await;

    session.idled(IdleThen::Lock).await.unwrap();
    session.idled(IdleThen::Do(Action::Suspend)).await.unwrap();

    assert_eq!(calls(&machine), ["Lock", "Suspend false"]);
}

/// What the session's notification service was asked to show: the summary and the body.
struct Notifications(Shared);

#[interface(name = "org.freedesktop.Notifications")]
impl Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app: String,
        _replaces: u32,
        _icon: String,
        summary: String,
        body: String,
        _actions: Vec<String>,
        _hints: std::collections::HashMap<String, zbus::OwnedVariant>,
        _timeout: i32,
    ) -> u32 {
        let mut machine = self.0.lock().unwrap();
        machine.calls.push(format!("Notify {summary} | {body}"));
        // The charger is plugged in while the notice is on its way to the screen.
        if machine.plug_on_notice {
            machine.on_battery = false;
        }
        1
    }
}

async fn with_notifications(server: &Connection, machine: &Shared) {
    server
        .object_server()
        .at(
            "/org/freedesktop/Notifications",
            Notifications(machine.clone()),
        )
        .await
        .unwrap();
    server
        .request_name("org.freedesktop.Notifications")
        .await
        .unwrap();
}

fn notices(machine: &Shared) -> Vec<String> {
    calls(machine)
        .into_iter()
        .filter(|c| c.starts_with("Notify"))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_action_that_cannot_be_done_is_told_to_the_user() {
    let (mut session, machine, server, _bus) = fake().await;
    with_notifications(&server, &machine).await;
    machine.lock().unwrap().can = "challenge";

    session.look(&suspend_on_lid()).await.unwrap();
    machine.lock().unwrap().lid_closed = true;
    assert!(session.look(&suspend_on_lid()).await.is_err());

    let told = notices(&machine);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains("suspend") && told[0].contains("challenge"),
        "{told:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_low_battery_is_announced_before_what_it_does() {
    let (mut session, machine, server, _bus) = fake().await;
    with_notifications(&server, &machine).await;
    let mut power = SessionPower {
        low_battery: Some("suspend".to_owned()),
        ..SessionPower::default()
    };
    power.battery.lid = Some("nothing".to_owned());
    // The fake battery reports 60 %: the charge has to fall to be low, so it is read twice.
    session.look(&power).await.unwrap();
    let low = SessionPower {
        low_battery: Some("suspend".to_owned()),
        ..power.clone()
    };
    machine.lock().unwrap().percentage = 15.0;
    session.look(&low).await.unwrap();

    let all = calls(&machine);
    let told = all.iter().position(|c| c.starts_with("Notify")).unwrap();
    let suspended = all.iter().position(|c| c.starts_with("Suspend")).unwrap();
    assert!(told < suspended, "{all:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lock_that_fails_is_announced() {
    let (mut session, machine, server, _bus) = fake().await;
    with_notifications(&server, &machine).await;
    machine.lock().unwrap().lock_result = "failed";
    session.delay_sleep().await.unwrap();

    let _ = session.sleeping(true).await;

    assert_eq!(notices(&machine).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_charge_is_only_asked_for_when_something_is_to_be_done_about_it() {
    let (mut session, machine, _server, _bus) = fake().await;
    session.look(&SessionPower::default()).await.unwrap();
    assert_eq!(machine.lock().unwrap().charge_reads, 0);

    let power = SessionPower {
        low_battery: Some("suspend".to_owned()),
        ..SessionPower::default()
    };
    session.look(&power).await.unwrap();
    assert_eq!(machine.lock().unwrap().charge_reads, 1);
}
