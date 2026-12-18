use std::{fs::File, io::Write, thread};

use super::*;

/// A pipe with `content` written by a thread of its own, which closes it unless `keep_open`.
fn pipe_with(content: Vec<u8>, keep_open: Option<Duration>) -> OwnedFd {
    let (read, write) = rustix::pipe::pipe().unwrap();
    thread::spawn(move || {
        let mut write = File::from(write);
        let _ = write.write_all(&content);
        if let Some(open) = keep_open {
            thread::sleep(open);
        }
    });
    read
}

#[test]
fn everything_up_to_the_limit_is_read() {
    let pipe = pipe_with(b"hello".to_vec(), None);
    assert_eq!(up_to(&pipe, 5, WAIT), Ok(b"hello".to_vec()));
    let big = vec![1_u8; 200_000];
    let pipe = pipe_with(big.clone(), None);
    assert_eq!(up_to(&pipe, 200_000, WAIT), Ok(big));
}

#[test]
fn nothing_is_an_empty_content() {
    let pipe = pipe_with(Vec::new(), None);
    assert_eq!(up_to(&pipe, 5, WAIT), Ok(Vec::new()));
}

#[test]
fn one_byte_over_the_limit_is_too_long() {
    let pipe = pipe_with(b"hello!".to_vec(), None);
    assert_eq!(up_to(&pipe, 5, WAIT), Err(Fail::TooLong));
    let pipe = pipe_with(vec![0; 100_000], None);
    assert_eq!(up_to(&pipe, 99_999, WAIT), Err(Fail::TooLong));
}

#[test]
fn a_program_that_does_not_finish_is_slow() {
    let pipe = pipe_with(b"x".to_vec(), Some(Duration::from_secs(3)));
    assert_eq!(up_to(&pipe, 5, Duration::from_millis(200)), Err(Fail::Slow));
}

#[test]
fn a_program_that_says_nothing_is_slow_too() {
    let pipe = pipe_with(Vec::new(), Some(Duration::from_secs(3)));
    let started = Instant::now();
    assert_eq!(up_to(&pipe, 5, Duration::from_millis(150)), Err(Fail::Slow));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn the_time_to_give_it_all_is_five_seconds() {
    assert_eq!(WAIT, Duration::from_secs(5));
}

#[test]
fn at_most_four_reads_go_on_at_once() {
    assert_eq!(MOST_READING, 4);
    assert!(may_start(0) && may_start(3));
    assert!(!may_start(4) && !may_start(5));
}
