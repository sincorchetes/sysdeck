//! A `pam_start` that does not keep its word, which the real one cannot be made to do.

use super::*;
use crate::{Kind, Reply, Style};

struct Silent;

impl Conversation for Silent {
    fn ask(&mut self, _: Style, _: &[u8]) -> Reply {
        Reply::Cancel
    }
}

fn failure_of(code: c_int) -> (Kind, c_int) {
    let failure = Raw::start_with(Box::new(Silent), |_, _| code)
        .err()
        .expect("there is no handle, so there is no login");
    (failure.kind(), failure.code())
}

#[test]
fn a_start_that_fails_gives_its_code() {
    assert_eq!(failure_of(5), (Kind::Unavailable, 5));
}

#[test]
fn a_start_that_says_yes_with_no_handle_is_a_failure_of_the_system() {
    assert_eq!(failure_of(0), (Kind::Unavailable, PAM_SYSTEM_ERR));
}

#[test]
#[allow(unsafe_code)]
fn a_start_that_fails_with_a_handle_is_still_a_failure() {
    let failure = Raw::start_with(Box::new(Silent), |_, handle| {
        // SAFETY: `handle` can be written; the pointer is never used as a handle.
        unsafe { *handle = ptr::dangling_mut() };
        5
    })
    .err();

    assert_eq!(failure.map(|failure| failure.code()), Some(5));
}
