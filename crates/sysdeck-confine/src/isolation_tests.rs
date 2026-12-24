#![allow(clippy::unwrap_used)]

use std::net::{TcpListener, TcpStream};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::os::unix::process::parent_id;
use std::path::PathBuf;
use std::process::Command;

use super::tests::{CHILD, in_a_child, refused};
use super::*;

const ISOLATED: &str = "isolation_tests::an_isolated_process_is_cut_off_from_what_is_outside_it";
const FREE: &str =
    "isolation_tests::a_program_that_is_only_confined_keeps_its_network_and_its_signals";

/// The name that the test, outside, gives to the socket of the abstract namespace that the child,
/// inside, is or is not to reach. It is made from the process of the test, which the child knows,
/// and from a label, so that two tests of the same process do not take the same name.
fn outside_name(test_process: u32, label: &str) -> String {
    format!("sysdeck-confine-{label}-{test_process}")
}

/// A socket of the abstract namespace of this process, outside the child, for the child to reach.
fn listen_outside(label: &str) -> UnixListener {
    let address = SocketAddr::from_abstract_name(outside_name(std::process::id(), label)).unwrap();
    UnixListener::bind_addr(&address).unwrap()
}

/// Whether `sh` can signal the process `pid`, which is only to be asked of a signal of no effect.
fn can_signal(pid: u32) -> bool {
    signal_of_no_effect(&pid.to_string()).status.success()
}

/// `sh` sends the signal of no effect to `target` (a number, or `$$` for itself). Its error is read
/// from a pipe: a confined process cannot open `/dev/null` to write.
fn signal_of_no_effect(target: &str) -> std::process::Output {
    Command::new("sh")
        .args(["-c", &format!("kill -0 {target}")])
        .output()
        .unwrap()
}

/// What the child does: isolates itself and tries what is outside, then what is inside.
fn child(root: PathBuf) {
    let a = root.join("a");
    let outside = parent_id();
    match isolate_places(&[Place::Folder(&a)]) {
        Ok(Confined::Not) => return println!("SKIPPED"),
        // A kernel that knows less of Landlock holds back less: there is nothing to say of it.
        Ok(Confined::Partly) => return println!("PARTIAL"),
        Ok(Confined::Fully) => {}
        Err(error) => panic!("{error}"),
    }
    // Inside first, so that a refusal below is not because `sh` or the sockets do not work at all.
    let mine =
        SocketAddr::from_abstract_name(format!("sysdeck-confine-inside-{}", std::process::id()))
            .unwrap();
    let listener = UnixListener::bind_addr(&mine).unwrap();
    UnixStream::connect_addr(&mine).unwrap();
    drop(listener);
    // Itself, a process that is inside. (Not the process of this test: Landlock confines the
    // thread that asks, and the thread that leads the process is not it, so it is outside.)
    let itself = signal_of_no_effect("$$");
    assert!(
        itself.status.success(),
        "it cannot signal itself: {:?} {}",
        itself.status,
        String::from_utf8_lossy(&itself.stderr)
    );
    std::fs::write(a.join("x"), b"in").unwrap();

    // Outside: no TCP, no abstract socket that another process made, no signal to another process.
    assert!(refused(TcpListener::bind("127.0.0.1:0").unwrap_err()));
    assert!(refused(TcpStream::connect("127.0.0.1:9").unwrap_err()));
    let address = SocketAddr::from_abstract_name(outside_name(outside, "isolated")).unwrap();
    assert!(refused(UnixStream::connect_addr(&address).unwrap_err()));
    assert!(!can_signal(outside), "a signal reached a process outside");
    println!("ISOLATED");
}

#[test]
fn an_isolated_process_is_cut_off_from_what_is_outside_it() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child(PathBuf::from(root));
    }
    let _outside = listen_outside("isolated");
    let said = in_a_child(ISOLATED, "isolated");
    assert!(
        ["ISOLATED", "PARTIAL", "SKIPPED"]
            .iter()
            .any(|word| said.contains(word)),
        "{said}"
    );
    // On a kernel that has Landlock 6 the three rights are there: it is not to be partial.
    let has = std::fs::read_to_string("/sys/kernel/security/lsm")
        .is_ok_and(|list| list.contains("landlock"));
    if has && kernel_has_isolation() {
        assert!(said.contains("ISOLATED"), "{said}");
    }
}

/// Landlock 6 is in the kernel 6.12 and later.
fn kernel_has_isolation() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let mut numbers = release
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<u32>().ok());
    matches!(
        (numbers.next(), numbers.next()),
        (Some(major), Some(minor)) if (major, minor) >= (6, 12)
    )
}

#[test]
fn a_program_that_is_only_confined_keeps_its_network_and_its_signals() {
    // The other services use `confine_places`, which holds back writes and nothing else.
    if let Some(root) = std::env::var_os(CHILD) {
        let a = PathBuf::from(root).join("a");
        let outside = parent_id();
        match confine_places(&[Place::Folder(&a)]) {
            Ok(Confined::Not) => return println!("SKIPPED"),
            Ok(_) => {}
            Err(error) => panic!("{error}"),
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let address = SocketAddr::from_abstract_name(outside_name(outside, "free")).unwrap();
        UnixStream::connect_addr(&address).unwrap();
        assert!(can_signal(outside));
        return println!("FREE");
    }
    let _outside = listen_outside("free");
    let said = in_a_child(FREE, "free");
    assert!(said.contains("FREE") || said.contains("SKIPPED"), "{said}");
}
