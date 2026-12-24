use std::os::unix::net::UnixStream;

use super::*;

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// This test program's own file name, which is what it is told by.
fn this_program() -> String {
    let exe = std::env::current_exe().unwrap();
    exe.file_name().unwrap().to_str().unwrap().to_owned()
}

/// A socket whose other end is this process, which is what a `socketpair` says.
fn a_socket_of_ours() -> UnixStream {
    UnixStream::pair().unwrap().0
}

#[test]
fn the_program_that_is_named_and_kept_is_the_client() {
    let socket = a_socket_of_ours();
    assert_eq!(
        check_client(&socket, Path::new("/proc"), me(), &this_program()),
        Ok(())
    );
}

#[test]
fn another_name_is_not_the_client_and_is_said_with_the_path() {
    let socket = a_socket_of_ours();
    let said = check_client(&socket, Path::new("/proc"), me(), "sysdeck-clipboardd");
    assert!(matches!(said, Err(Denied::NotOwner(path)) if !path.is_empty()));
}

#[test]
fn a_file_that_is_not_kept_by_the_trusted_user_is_not_the_client() {
    let socket = a_socket_of_ours();
    let not_me = me().wrapping_add(1);
    let said = check_client(&socket, Path::new("/proc"), not_me, &this_program());
    assert!(matches!(said, Err(Denied::NotOwner(_))));
}

#[test]
fn a_proc_that_cannot_be_read_tells_nothing() {
    let socket = a_socket_of_ours();
    let said = check_client(&socket, Path::new("/nowhere"), me(), &this_program());
    assert_eq!(said, Err(Denied::Unknown));
}

#[test]
fn what_is_not_a_socket_tells_nothing() {
    let file = std::fs::File::open("/dev/null").unwrap();
    assert_eq!(
        check_client(&file, Path::new("/proc"), me(), &this_program()),
        Err(Denied::Unknown)
    );
}
