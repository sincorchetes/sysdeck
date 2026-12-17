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
