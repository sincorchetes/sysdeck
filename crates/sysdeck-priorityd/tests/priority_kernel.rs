//! Integration test: `PriorityService` with the real kernel behind it, on a private bus
//! and with a real process whose niceness is read back from `/proc`.

mod common;

use std::{
    fs,
    process::{Child, Command},
};

use common::{fdo_error, kind, own_uid, serve};
use sysdeck_authz::testing::AllowAll;
use sysdeck_core::{
    daemon::set_priority,
    host::{priority::Nice, process::parse},
};
use sysdeck_priorityd::reprioritizer::Kernel;
use sysdeck_testutil::PrivateBus;

/// A process that does nothing for a while; killed when the test ends.
struct Sleeper(Child);

impl Sleeper {
    fn new() -> Self {
        Self(Command::new("sleep").arg("30").spawn().unwrap())
    }

    fn stat(&self) -> parse::Stat {
        let text = fs::read_to_string(format!("/proc/{}/stat", self.0.id())).unwrap();
        parse::stat(&text).unwrap()
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_niceness_changes_and_the_journal_names_the_process() {
    let sleeper = Sleeper::new();
    let bus = PrivateBus::start();
    let (_server, lines) = serve(&bus, Kernel, AllowAll).await;
    let client = bus.connect().await;

    // A higher niceness is allowed to anyone, so this runs without the capability.
    let pid = sleeper.0.id();
    set_priority(
        &client,
        pid,
        sleeper.stat().start_ticks,
        Nice::ALL[6],
        false,
    )
    .await
    .unwrap();

    assert_eq!(sleeper.stat().nice, 10);
    let want = format!(
        "uid {} asked \"nice 10\" for pid {pid} (sleep): done",
        own_uid()
    );
    assert_eq!(*lines.lock().unwrap(), [want]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_process_that_changed_is_left_alone() {
    let sleeper = Sleeper::new();
    let before = sleeper.stat().nice;
    let bus = PrivateBus::start();
    let (_server, _lines) = serve(&bus, Kernel, AllowAll).await;
    let client = bus.connect().await;

    let error = set_priority(&client, sleeper.0.id(), 1, Nice::ALL[6], false)
        .await
        .unwrap_err();

    assert_eq!(kind(&fdo_error(error)), "UnixProcessIdUnknown");
    assert_eq!(sleeper.stat().nice, before);
}
