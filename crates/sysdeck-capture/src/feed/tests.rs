use super::*;

#[test]
fn a_modifier_is_two_halves_high_first() {
    assert_eq!(split_modifier(0), (0, 0));
    assert_eq!(split_modifier(0x0000_0001_0000_0002), (1, 2));
    assert_eq!(split_modifier(0x0300_0000_0000_0001), (0x0300_0000, 1));
    // The invalid one, which means that the card chooses.
    assert_eq!(split_modifier(u64::MAX), (u32::MAX, u32::MAX));
    assert_eq!(split_modifier(0xffff_ffff), (0, u32::MAX));
}

#[test]
fn a_socket_that_would_block_is_waited_for_and_any_other_error_is_one() {
    let blocked = |kind| Err(WaylandError::Io(io::Error::from(kind)));
    assert!(patient(blocked(io::ErrorKind::WouldBlock)).is_ok());
    assert!(patient(blocked(io::ErrorKind::BrokenPipe)).is_err());
    assert!(patient(blocked(io::ErrorKind::PermissionDenied)).is_err());
    assert!(patient(Ok(())).is_ok());
}
