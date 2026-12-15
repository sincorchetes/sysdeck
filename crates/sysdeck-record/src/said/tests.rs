use std::io::{self, Read};

use super::*;

#[test]
fn the_last_lines_that_say_something_are_told() {
    let text = "banner\n\nfirst\n  second  \n\nthird\nfourth\n";
    assert_eq!(told(text), "second / third / fourth");
    assert_eq!(told("only one\n"), "only one");
    assert_eq!(told(""), "");
    assert_eq!(told("\n  \n\t\n"), "");
}

#[test]
fn what_could_be_taken_for_more_than_text_is_left_out() {
    assert_eq!(
        told("bad\u{1b}[31m red\u{7} bell\r\nnext\u{0}"),
        "bad[31m red bell / next"
    );
}

#[test]
fn a_long_line_is_cut_with_a_sign_of_it() {
    let long = "x".repeat(LONGEST + 50);
    let said = told(&long);
    assert_eq!(said.chars().count(), LONGEST + 1);
    assert!(said.ends_with('…'));
    // Exactly the longest is kept whole.
    let exact = "y".repeat(LONGEST);
    assert_eq!(told(&exact), exact);
}

#[test]
fn only_the_end_of_what_is_read_is_kept() {
    let mut text = "old\n".repeat(KEPT);
    text.push_str("the reason\n");
    assert_eq!(tail(text.as_bytes()), "old / old / the reason");
}

#[test]
fn bytes_that_are_not_text_are_read_as_far_as_they_go() {
    assert_eq!(
        tail(&b"fine\n\xff\xfe broken\n"[..]),
        "fine / \u{fffd}\u{fffd} broken"
    );
}

/// A reader that gives something and then fails.
struct Breaks(bool);

impl Read for Breaks {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.0 {
            return Err(io::Error::other("broken"));
        }
        self.0 = true;
        let said = b"part of it\n";
        buffer[..said.len()].copy_from_slice(said);
        Ok(said.len())
    }
}

#[test]
fn a_reader_that_fails_gives_what_it_had_given() {
    assert_eq!(tail(Breaks(false)), "part of it");
}

#[test]
fn the_error_says_what_the_encoder_said_only_if_it_said_something() {
    assert_eq!(explained("the encoder failed", ""), "the encoder failed");
    assert_eq!(
        explained("the encoder failed", "Unknown encoder 'libx264'"),
        "the encoder failed: Unknown encoder 'libx264'"
    );
}
