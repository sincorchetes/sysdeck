use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

pub(super) type Calls = Arc<Mutex<Vec<String>>>;

/// The session of logind, which remembers the lights it was asked to set.
struct LoginSession(Calls);

#[interface(name = "org.freedesktop.login1.Session")]
impl LoginSession {
    fn set_brightness(&self, subsystem: String, name: String, value: u32) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{subsystem} {name} {value}"));
    }
}

/// A folder of backlights of its own, taken away at the end.
pub(super) struct Sysfs(PathBuf);

impl Sysfs {
    pub(super) fn path(&self) -> &std::path::Path {
        &self.0
    }

    pub(super) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("sysdeck-dim-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub(super) fn light(&self, name: &str, now: &str, max: &str) {
        let dir = self.0.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("brightness"), format!("{now}\n")).unwrap();
        fs::write(dir.join("max_brightness"), format!("{max}\n")).unwrap();
    }

    pub(super) fn now(&self, name: &str, now: u32) {
        fs::write(self.0.join(name).join("brightness"), format!("{now}\n")).unwrap();
    }
}

impl Drop for Sysfs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) async fn logind() -> (Connection, Calls, Connection, PrivateBus) {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let server = bus.connect().await;
    server
        .object_server()
        .at(SESSION_PATH, LoginSession(calls.clone()))
        .await
        .unwrap();
    server.request_name(LOGIN).await.unwrap();
    (bus.connect().await, calls, server, bus)
}

pub(super) fn asked(calls: &Calls) -> Vec<String> {
    calls.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_light_goes_down_to_a_third_once_and_is_remembered() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    let mut dimmer = Dimmer::at(&sysfs.0);

    dimmer.dim(&system).await.unwrap();
    dimmer.dim(&system).await.unwrap();

    assert_eq!(asked(&calls), ["backlight intel_backlight 300"]);
    assert!(dimmer.is_dimmed());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_light_comes_back_as_it_was_if_nobody_touched_it() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    let mut dimmer = Dimmer::at(&sysfs.0);
    dimmer.dim(&system).await.unwrap();
    // What the kernel says once logind has set it.
    sysfs.now("intel_backlight", 300);

    dimmer.restore(&system).await.unwrap();

    assert_eq!(
        asked(&calls),
        [
            "backlight intel_backlight 300",
            "backlight intel_backlight 1000"
        ]
    );
    assert!(!dimmer.is_dimmed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_light_somebody_set_meanwhile_is_theirs() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    let mut dimmer = Dimmer::at(&sysfs.0);
    dimmer.dim(&system).await.unwrap();
    sysfs.now("intel_backlight", 700);

    dimmer.restore(&system).await.unwrap();

    assert_eq!(asked(&calls), ["backlight intel_backlight 300"]);
    assert!(!dimmer.is_dimmed());
}

#[tokio::test(flavor = "multi_thread")]
async fn coming_back_with_nothing_dimmed_asks_for_nothing() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    let mut dimmer = Dimmer::at(&sysfs.0);

    dimmer.restore(&system).await.unwrap();

    assert!(asked(&calls).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_no_backlight_or_one_already_at_its_lowest_is_left_alone() {
    let (system, calls, _server, _bus) = logind().await;
    let none = Sysfs::new();
    let mut dimmer = Dimmer::at(&none.0);
    dimmer.dim(&system).await.unwrap();
    assert!(!dimmer.is_dimmed());

    let lowest = Sysfs::new();
    lowest.light("intel_backlight", "1", "2000");
    let mut dimmer = Dimmer::at(&lowest.0);
    dimmer.dim(&system).await.unwrap();
    assert!(!dimmer.is_dimmed());

    let missing = Dimmer::at("/nonexistent/backlight");
    assert!(!missing.is_dimmed());
    assert!(asked(&calls).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn of_several_backlights_the_one_with_the_most_steps_is_dimmed() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("acpi_video0", "10", "15");
    sysfs.light("intel_backlight", "48000", "96000");
    sysfs.light("amdgpu_bl1", "100", "255");
    let mut dimmer = Dimmer::at(&sysfs.0);

    dimmer.dim(&system).await.unwrap();

    assert_eq!(asked(&calls), ["backlight intel_backlight 14400"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_with_as_many_steps_the_first_by_name_is_dimmed() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("b_light", "100", "255");
    sysfs.light("a_light", "100", "255");
    let mut dimmer = Dimmer::at(&sysfs.0);

    dimmer.dim(&system).await.unwrap();

    assert_eq!(asked(&calls), ["backlight a_light 30"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_sys_says_that_is_not_a_light_is_not_believed() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("not a name", "1000", "2000");
    sysfs.light(".hidden", "1000", "2000");
    sysfs.light("garbled", "bright", "2000");
    sysfs.light("no_range", "1000", "0");
    sysfs.light("negative", "-5", "2000");
    sysfs.light("huge", &"9".repeat(100), "2000");
    let mut dimmer = Dimmer::at(&sysfs.0);

    dimmer.dim(&system).await.unwrap();

    assert!(asked(&calls).is_empty());
    assert!(!dimmer.is_dimmed());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_session_dims_when_due_and_gives_the_light_back_when_somebody_is_back() {
    use sysdeck_core::session_power::IdleThen;

    use crate::session::Session;

    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    let mut session = Session::new(system.clone(), system).dimming_with(Dimmer::at(&sysfs.0));

    session.idled(IdleThen::Dim).await.unwrap();
    assert!(session.is_dimmed());
    sysfs.now("intel_backlight", 300);
    session.woke().await.unwrap();

    assert!(!session.is_dimmed());
    assert_eq!(
        asked(&calls),
        [
            "backlight intel_backlight 300",
            "backlight intel_backlight 1000"
        ]
    );
}

#[test]
fn only_a_plain_name_is_a_name() {
    for good in [
        "intel_backlight",
        "amdgpu_bl1",
        "acpi_video0",
        "nvidia_0",
        "a-b.c:d",
    ] {
        assert!(plain(good), "{good}");
    }
    for bad in ["", ".hidden", "a b", "a/b", "..", &"x".repeat(65)] {
        assert!(!plain(bad), "{bad:?}");
    }
}
