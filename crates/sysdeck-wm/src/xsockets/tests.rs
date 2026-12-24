#![allow(clippy::unwrap_used)]

use super::*;
use rustix::io::fcntl_getfd;
use std::os::unix::net::UnixStream;

#[test]
fn a_display_is_free_until_it_is_bound_and_free_again_when_it_is_let_go() {
    let number = 9001;
    assert!(is_free(number));
    let sockets = XSockets::bind(number).unwrap();
    assert!(!is_free(number));
    assert!(XSockets::bind(number).is_err());
    drop(sockets);
    assert!(is_free(number));
    assert!(paths(number).iter().all(|path| !Path::new(path).exists()));
}

#[test]
fn a_program_can_connect_by_the_file_and_by_the_abstract_socket() {
    let number = 9002;
    assert!(is_free(number)); // sweeps what a test that was killed left
    let sockets = XSockets::bind(number).unwrap();
    let [socket, _] = paths(number);
    UnixStream::connect(&socket).unwrap();
    let name = SocketAddr::from_abstract_name(socket.as_bytes());
    let name = name.unwrap();
    UnixStream::connect_addr(&name).unwrap();
    for listener in sockets.listeners() {
        listener.accept().unwrap();
    }
}

#[test]
fn the_socket_of_the_file_system_is_for_the_user_alone_whatever_the_umask() {
    let number = 9006;
    assert!(is_free(number)); // sweeps what a test that was killed left
    let before = rustix::process::umask(rustix::fs::Mode::empty());
    let sockets = XSockets::bind(number);
    rustix::process::umask(before);
    let sockets = sockets.unwrap();
    let [socket, _] = paths(number);
    let mode = fs::metadata(&socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    drop(sockets);
}

#[test]
fn what_a_program_that_is_gone_left_is_taken_over() {
    let number = 9003;
    let [socket, lock] = paths(number);
    fs::write(&lock, "2147483646\n").unwrap();
    fs::write(&socket, "").unwrap();
    assert!(is_free(number));
    assert!(!Path::new(&lock).exists() && !Path::new(&socket).exists());
}

#[test]
fn a_display_with_a_lock_of_a_live_process_is_not_free() {
    let number = 9004;
    let [_, lock] = paths(number);
    fs::write(&lock, format!("{:>10}\n", process::id())).unwrap();
    assert!(!is_free(number));
    let _ = fs::remove_file(lock);
}

#[test]
fn a_lock_that_is_a_link_is_not_ours_to_take_over_and_the_display_is_not_free() {
    let number = 9007;
    let [_, lock] = paths(number);
    let _ = fs::remove_file(&lock);
    // A link to a file that says a process that is gone: what a stranger would leave.
    let target = format!("{lock}.target");
    fs::write(&target, "2147483646\n").unwrap();
    std::os::unix::fs::symlink(&target, &lock).unwrap();
    assert!(!is_free(number));
    assert!(
        fs::symlink_metadata(&lock).is_ok(),
        "the link was not touched"
    );
    let _ = fs::remove_file(&lock);
    let _ = fs::remove_file(&target);
}

#[test]
fn a_lock_with_nothing_readable_in_it_and_no_socket_is_not_free_but_does_not_stop_a_clean_one() {
    let number = 9008;
    let [socket, lock] = paths(number);
    fs::write(&lock, "not a number").unwrap();
    assert!(!is_free(number));
    let _ = fs::remove_file(&lock);
    assert!(is_free(number));
    fs::write(&socket, "").unwrap();
    assert!(!is_free(number));
    let _ = fs::remove_file(&socket);
}

#[test]
fn the_sockets_are_open_to_the_program_only_while_it_starts() {
    let number = 9005;
    assert!(is_free(number)); // sweeps what a test that was killed left
    let sockets = XSockets::bind(number).unwrap();
    let closed_on_exec =
        |l: &UnixListener| fcntl_getfd(l).map(|flags| flags.contains(FdFlags::CLOEXEC));
    assert!(
        sockets
            .listeners()
            .iter()
            .all(|l| closed_on_exec(l) == Ok(true))
    );
    let inside = sockets
        .lent(|descriptors| {
            (
                descriptors.len(),
                sockets
                    .listeners()
                    .iter()
                    .all(|l| closed_on_exec(l) == Ok(false)),
            )
        })
        .unwrap();
    assert_eq!(inside, (2, true));
    assert!(
        sockets
            .listeners()
            .iter()
            .all(|l| closed_on_exec(l) == Ok(true))
    );
}
