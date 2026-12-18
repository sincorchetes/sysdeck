use std::os::fd::AsFd;

use super::*;

#[test]
fn the_owners_are_the_tui_the_window_the_helper_of_the_login_and_the_search() {
    assert_eq!(
        OWNERS,
        [
            "sysdeck",
            "sysdeck-window",
            "sysdeck-keyring-login",
            "sysdeck-keyring-search"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn on_the_bus_without_a_probe_nobody_is_told_and_so_nobody_is_let_in() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let other = bus.connect().await;
    let name = other.unique_name().unwrap().to_string();
    let owners = on_the_bus(bus.connect().await, Arc::new(Probe::gone()));
    assert_eq!(owners.check(&name).await, Err(Denied::Unknown));
}

#[test]
fn a_probe_that_cannot_start_is_one_that_is_gone() {
    // The test program has no probe next to it: the service says so and refuses everybody.
    let probe = start_probe();
    let pid = rustix::process::getpid().as_raw_nonzero().get() as u32;
    let pidfd = rustix::process::pidfd_open(
        rustix::process::Pid::from_raw(pid as i32).unwrap(),
        rustix::process::PidfdFlags::empty(),
    )
    .unwrap();
    assert_eq!(probe.identify(pid, pidfd.as_fd()), Err(Denied::Unknown));
}
