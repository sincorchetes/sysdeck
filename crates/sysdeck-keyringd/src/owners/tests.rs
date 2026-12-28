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

const OWNERS_UNIT: &str =
    include_str!("../../../../packaging/user/sysdeck-owners-keyringd@.service.in");
const PROGRAMS_UNIT: &str =
    include_str!("../../../../packaging/user/sysdeck-owners-keyringd-programs@.service.in");
const OWNERS_SOCKET: &str =
    include_str!("../../../../packaging/user/sysdeck-owners-keyringd.socket");
const PROGRAMS_SOCKET: &str =
    include_str!("../../../../packaging/user/sysdeck-owners-keyringd-programs.socket");
const SERVICE: &str = include_str!("../../../../packaging/user/sysdeck-keyringd.service.in");

fn exec_start(unit: &str) -> Vec<&str> {
    let line = unit
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .unwrap_or_default();
    line.split_whitespace().collect()
}

#[test]
fn the_unit_of_the_owners_works_for_this_service_and_names_its_owners() {
    let words = exec_start(OWNERS_UNIT);
    assert_eq!(
        words.first().copied(),
        Some("@BINDIR@/sysdeck-owners-probe")
    );
    assert_eq!(
        words.get(1..4),
        Some(&["--client", "sysdeck-keyringd", "0"][..])
    );
    assert_eq!(words.get(4..), Some(&OWNERS[..]));
    assert_eq!(ROOT, 0);
}

#[test]
fn the_unit_of_the_programs_tells_the_prompter_and_no_owner() {
    let words = exec_start(PROGRAMS_UNIT);
    assert_eq!(
        words.get(..4),
        Some(
            &[
                "@BINDIR@/sysdeck-owners-probe",
                "--client",
                "sysdeck-keyringd",
                "0"
            ][..]
        )
    );
    assert_eq!(words.get(4..), Some(&ASKED[..]));
    assert_eq!(ASKED, ["sysdeck-keyring-prompt"]);
    assert!(ASKED.iter().all(|asked| !OWNERS.contains(asked)));
}

#[test]
fn each_socket_is_where_the_service_looks_for_it() {
    for (socket, service) in [
        (OWNERS_SOCKET, OWNERS_SERVICE),
        (PROGRAMS_SOCKET, PROGRAMS_SERVICE),
    ] {
        let wanted = format!("ListenSequentialPacket=%t/sysdeck-owners/{service}.sock");
        assert!(socket.lines().any(|line| line == wanted), "{socket}");
        assert!(socket.lines().any(|line| line == "SocketMode=0600"));
        assert!(socket.lines().any(|line| line == "Accept=yes"));
    }
}

#[test]
fn the_service_needs_the_sockets_that_its_units_start() {
    let has = |wanted: &str| SERVICE.lines().any(|line| line == wanted);
    assert!(has(
        "Requires=sysdeck-owners-keyringd.socket sysdeck-owners-keyringd-programs.socket"
    ));
    assert!(has(
        "After=sysdeck-owners-keyringd.socket sysdeck-owners-keyringd-programs.socket"
    ));
}
