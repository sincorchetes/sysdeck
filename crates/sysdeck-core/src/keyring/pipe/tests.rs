use super::*;

/// A pipe with `bytes` written by another thread, as a caller does, so that more than a pipe
/// holds does not stop the test.
fn filled(bytes: Vec<u8>) -> OwnedFd {
    let (read, write) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    std::thread::spawn(move || {
        let _ = File::from(write).write_all(&bytes);
    });
    read
}

#[test]
fn what_is_given_is_taken_back_whole() {
    let fd = give("s3cret and more\nlines").unwrap();
    assert_eq!(take(fd).unwrap().as_str(), "s3cret and more\nlines");
}

#[test]
fn nothing_is_an_empty_text() {
    assert_eq!(take(give("").unwrap()).unwrap().as_str(), "");
}

#[test]
fn a_secret_of_the_most_goes_through_and_one_more_does_not() {
    let most = "a".repeat(MAX_SECRET);
    assert_eq!(take(give(&most).unwrap()).unwrap().len(), MAX_SECRET);
    assert_eq!(
        take(filled(vec![b'a'; MAX_SECRET + 1])).unwrap_err(),
        Refused::TooLong
    );
}

#[test]
fn what_is_not_text_is_refused() {
    assert_eq!(
        take(filled(vec![0xff, 0xfe])).unwrap_err(),
        Refused::NotText
    );
}

#[test]
fn nothing_longer_than_a_pipe_holds_is_given() {
    assert_eq!(give(&"a".repeat(MOST + 1)).unwrap_err(), Refused::TooLong);
}

#[test]
fn what_is_streamed_is_taken_up_to_its_limit_and_no_more() {
    let bytes = Zeroizing::new(vec![b'x'; 1_000_000]);
    let taken = take_up_to(stream(bytes).unwrap(), 1_000_000).unwrap();
    assert_eq!(taken.len(), 1_000_000);
    let more = Zeroizing::new(vec![b'x'; 1_000_001]);
    assert_eq!(
        take_up_to(stream(more).unwrap(), 1_000_000).unwrap_err(),
        Refused::TooLong
    );
    assert!(
        take_up_to(stream(Zeroizing::new(Vec::new())).unwrap(), 0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn bytes_that_are_not_text_are_still_bytes() {
    let taken = take_up_to(stream(Zeroizing::new(vec![0xff, 0, 1])).unwrap(), 10).unwrap();
    assert_eq!(taken.as_slice(), [0xff, 0, 1]);
}
