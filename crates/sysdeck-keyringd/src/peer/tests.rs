use std::{path::Path, thread, time::Duration};

use sysdeck_owners::{Probe, channel, serve::serve};
use sysdeck_testutil::PrivateBus;

use super::*;

/// A probe of programs of the test, served by a thread of it.
fn probe() -> Arc<Probe> {
    let (ours, theirs) = channel::pair().unwrap();
    // Long: the probe hashes the file of this test, which is large and not optimized.
    channel::bound_the_wait(&ours, Duration::from_secs(180)).unwrap();
    thread::spawn(move || serve(&theirs, Path::new("/proc"), 0, &[]));
    Arc::new(Probe::over(ours, None))
}

#[test]
fn only_the_whole_map_of_users_is_the_namespace_of_the_machine() {
    assert!(is_whole_map("         0          0 4294967295\n"));
    assert!(is_whole_map("0 0 4294967295"));
    for other in [
        "",
        "1000 1000 1\n",
        "0 1000 1\n",
        "0 0 1000\n",
        "0 0 4294967295\n1000 1000 1\n",
        "0 0 4294967295 7\n",
        "x",
    ] {
        assert!(!is_whole_map(other), "{other:?}");
    }
}

#[test]
fn the_programs_are_told_with_the_whole_map_or_with_a_probe_behind_a_socket() {
    let whole = "         0          0 4294967295\n";
    let alone = "      1000       1000          1\n";
    assert!(can_tell(whole, false));
    assert!(can_tell(alone, true));
    assert!(can_tell(whole, true));
    assert!(!can_tell(alone, false));
    assert!(!can_tell("", false));
}

#[test]
fn this_process_reads_its_own_map() {
    let map = own_map();
    assert_eq!(map, std::fs::read_to_string("/proc/self/uid_map").unwrap());
    assert!(map.split_whitespace().count() >= 3, "{map:?}");
    assert!(
        map.split_whitespace()
            .all(|word| word.parse::<u64>().is_ok())
    );
}

#[test]
fn a_probe_behind_a_socket_is_one_that_tells_wherever_the_service_lives() {
    // `Probe::over` with no process is the connection of a socket, as the unit of the probe has.
    assert!(probe().is_through_socket());
    assert!(!Probe::gone().is_through_socket());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bus_says_which_process_a_connection_is_and_the_probe_which_program() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    let peers = OnTheBus::new(bus.connect().await, probe());
    let name = client.unique_name().unwrap().to_string();
    let program = peers.identify(&name).await.unwrap();
    assert_eq!(
        program.exe,
        std::env::current_exe().unwrap().to_str().unwrap()
    );
    assert_eq!(program.hash.len(), 64);
    assert!(program.hash.chars().all(|c| c.is_ascii_hexdigit()));
    // The same program is the same program the next time.
    assert_eq!(peers.identify(&name).await.unwrap(), program);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_a_connection_is_gone() {
    let bus = PrivateBus::start();
    let peers = OnTheBus::new(bus.connect().await, probe());
    for name in [":1.99999", "not a name", "", "org.freedesktop.nobody"] {
        assert_eq!(peers.identify(name).await, Err(Unknown::Gone), "{name:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_probe_nobody_is_told() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    let peers = OnTheBus::new(bus.connect().await, Arc::new(Probe::gone()));
    let name = client.unique_name().unwrap().to_string();
    assert_eq!(peers.identify(&name).await, Err(Unknown::Gone));
}
