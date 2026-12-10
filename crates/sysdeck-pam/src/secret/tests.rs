use super::*;
use crate::wipe::WIPED;

#[test]
fn a_new_secret_is_empty() {
    let secret = Secret::new();
    assert!(secret.is_empty());
    assert_eq!(secret.len(), 0);
    assert_eq!(secret.as_bytes(), b"");
}

#[test]
fn what_was_put_in_is_what_comes_out() {
    let mut secret = Secret::from_bytes(b"hun").unwrap();
    secret.push(b't').unwrap();
    secret.extend(b"er2").unwrap();
    assert_eq!(secret.as_bytes(), b"hunter2");
    assert_eq!(secret.len(), 7);
    assert!(!secret.is_empty());
}

#[test]
fn bytes_that_are_not_text_are_kept_as_they_are() {
    let secret = Secret::from_bytes(&[0xFF, 0x00, 0xC3, 0x28]).unwrap();
    assert_eq!(secret.as_bytes(), [0xFF, 0x00, 0xC3, 0x28]);
}

#[test]
fn exactly_the_limit_fits_and_one_more_does_not() {
    assert!(Secret::from_bytes(&[1; MAX_SECRET]).is_ok());
    assert_eq!(
        Secret::from_bytes(&[1; MAX_SECRET + 1]).unwrap_err(),
        TooLong
    );
}

#[test]
fn a_full_secret_refuses_a_byte_and_stays_as_it_was() {
    let mut secret = Secret::from_bytes(&[7; MAX_SECRET]).unwrap();
    assert_eq!(secret.push(8), Err(TooLong));
    assert_eq!(secret.len(), MAX_SECRET);
    assert!(secret.as_bytes().iter().all(|&b| b == 7));
}

#[test]
fn adding_is_all_or_nothing() {
    let mut secret = Secret::from_bytes(&[1; MAX_SECRET - 12]).unwrap();
    assert_eq!(secret.extend(&[2; 13]), Err(TooLong));
    assert_eq!(secret.len(), MAX_SECRET - 12);
    assert!(secret.as_bytes().iter().all(|&b| b == 1));
    // The last byte of room is still there.
    secret.extend(&[3; 12]).unwrap();
    assert_eq!(secret.len(), MAX_SECRET);
}

#[test]
fn clearing_wipes_the_whole_block_and_not_only_the_used_part() {
    let mut secret = Secret::from_bytes(b"hunter2").unwrap();
    // Something written past the end of what is in use must go too.
    secret.block[100] = 0xAA;
    secret.clear();
    assert!(secret.is_empty());
    assert!(secret.block.iter().all(|&b| b == 0));
}

#[test]
fn a_cleared_secret_can_be_used_again() {
    let mut secret = Secret::from_bytes(b"first").unwrap();
    secret.clear();
    secret.extend(b"second").unwrap();
    assert_eq!(secret.as_bytes(), b"second");
}

#[test]
fn the_block_has_its_full_size_from_the_start_so_it_never_has_to_move() {
    let secret = Secret::new();
    assert_eq!(secret.block.len(), MAX_SECRET);
}

#[test]
fn reading_takes_exactly_the_bytes_asked_and_leaves_the_rest() {
    let mut stream: &[u8] = b"hunter2 and more";
    let secret = Secret::read_from(&mut stream, 7).unwrap();
    assert_eq!(secret.as_bytes(), b"hunter2");
    assert_eq!(stream, b" and more");
}

#[test]
fn reading_more_than_a_secret_may_hold_is_refused_before_reading() {
    let mut stream: &[u8] = &[1; MAX_SECRET + 1];
    let error = Secret::read_from(&mut stream, MAX_SECRET + 1).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(stream.len(), MAX_SECRET + 1, "nothing was read");
}

#[test]
fn reading_the_limit_exactly_works_and_a_short_stream_is_an_error() {
    let mut full: &[u8] = &[9; MAX_SECRET];
    assert_eq!(
        Secret::read_from(&mut full, MAX_SECRET).unwrap().len(),
        MAX_SECRET
    );
    let mut short: &[u8] = b"abc";
    let error = Secret::read_from(&mut short, 4).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
}

#[test]
fn dropping_a_secret_wipes_its_whole_block() {
    let secret = Secret::from_bytes(b"gone").unwrap();
    let before = WIPED.get();

    drop(secret);

    assert_eq!(WIPED.get() - before, MAX_SECRET);
}

#[test]
fn truncating_wipes_what_is_cut_off_and_no_more() {
    let mut secret = Secret::from_bytes(b"hunter2").unwrap();
    let before = WIPED.get();

    secret.truncate(4);
    secret.truncate(4);
    secret.truncate(100);

    assert_eq!(secret.as_bytes(), b"hunt");
    assert_eq!(WIPED.get() - before, 3);
}

#[test]
fn debug_does_not_show_what_it_holds() {
    let shown = format!("{:?}", Secret::from_bytes(b"hunter2").unwrap());
    assert_eq!(shown, "Secret(..)");
}
