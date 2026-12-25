use super::*;

#[test]
fn a_socket_that_would_block_is_waited_for_and_any_other_error_is_one() {
    let blocked = |kind| Err(WaylandError::Io(io::Error::from(kind)));
    assert!(patient(blocked(io::ErrorKind::WouldBlock)).is_ok());
    assert!(patient(blocked(io::ErrorKind::BrokenPipe)).is_err());
    assert!(patient(blocked(io::ErrorKind::PermissionDenied)).is_err());
    assert!(patient(Ok(())).is_ok());
}
