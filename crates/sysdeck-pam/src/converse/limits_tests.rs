//! The callback on its edges: the limits, the null pointers, the styles that are refused, a
//! cancel, a reply that does not fit, a NUL, a panic. Whatever was allocated before a failure is
//! wiped and freed.

#![allow(unsafe_code)]

use super::{
    support::{answer, call, run, scripted},
    *,
};
use crate::testing::{checked_free, freed, freed_sizes};

#[test]
fn from_one_to_thirty_two_messages_only() {
    for (count, ok) in [(0, false), (1, true), (32, true), (33, false)] {
        let (mut handler, log) = scripted((0..count).map(|_| Reply::Nothing).collect());
        let messages = vec![(4, &b"info"[..]); count];

        let outcome = call(&mut handler, &messages);

        assert_eq!(outcome.code == PAM_SUCCESS, ok, "{count} messages");
        if !ok {
            assert!(
                log.borrow().is_empty(),
                "nothing was asked for {count} messages"
            );
        }
    }
}

#[test]
fn a_negative_count_is_refused_before_anything_is_read() {
    let (mut handler, log) = scripted(vec![]);
    let outcome = run(&mut handler, -1, ptr::null());
    assert_eq!(outcome.code, PAM_CONV_ERR);
    assert!(log.borrow().is_empty());
    assert!(!outcome.handed_over);
}

#[test]
fn a_null_pointer_in_the_call_is_refused() {
    let (mut handler, _) = scripted(vec![]);
    let message = PamMessage {
        msg_style: 4,
        msg: c"x".as_ptr(),
    };
    let pointers = [ptr::from_ref(&message)];
    let mut out: *mut PamResponse = ptr::null_mut();
    let appdata = ptr::from_mut(&mut handler).cast::<c_void>();

    // SAFETY: each call has one null argument, which `converse_with` checks before using any.
    unsafe {
        assert_eq!(
            converse_with(checked_free, 1, ptr::null(), &mut out, appdata),
            PAM_CONV_ERR
        );
        assert_eq!(
            converse_with(checked_free, 1, pointers.as_ptr(), ptr::null_mut(), appdata),
            PAM_CONV_ERR
        );
        assert_eq!(
            converse_with(
                checked_free,
                1,
                pointers.as_ptr(),
                &mut out,
                ptr::null_mut()
            ),
            PAM_CONV_ERR
        );
    }
    assert!(out.is_null());
}

#[test]
fn a_null_message_or_a_null_text_is_refused_and_what_was_allocated_is_wiped_and_freed() {
    for null_text in [false, true] {
        let (mut handler, _) = scripted(vec![answer(b"first")]);
        let first = PamMessage {
            msg_style: 1,
            msg: c"Password: ".as_ptr(),
        };
        let broken = PamMessage {
            msg_style: 4,
            msg: ptr::null(),
        };
        let second: *const PamMessage = if null_text { &broken } else { ptr::null() };
        let pointers = [ptr::from_ref(&first), second];

        let outcome = run(&mut handler, 2, pointers.as_ptr());

        assert_eq!(outcome.code, PAM_CONV_ERR);
        assert!(!outcome.handed_over);
        // The answer to the first message and the array: both wiped (checked) and freed.
        assert_eq!(freed(), 2);
    }
}

#[test]
fn a_text_of_the_limit_is_taken_and_one_byte_more_is_refused() {
    let (mut handler, _) = scripted(vec![Reply::Nothing]);
    assert_eq!(
        call(&mut handler, &[(4, &[b'a'; MAX_MSG_SIZE])]).code,
        PAM_SUCCESS
    );

    let (mut handler, log) = scripted(vec![Reply::Nothing]);
    assert_eq!(
        call(&mut handler, &[(4, &[b'a'; MAX_MSG_SIZE + 1])]).code,
        PAM_CONV_ERR
    );
    assert!(
        log.borrow().is_empty(),
        "a text over the limit is not shown to anyone"
    );
}

#[test]
fn the_styles_that_are_not_ours_are_refused_before_the_conversation_hears_of_them() {
    // 5 is a yes/no question and 7 is binary data (extensions of Linux-PAM); 0 and 99 are nothing.
    for style in [0, 5, 7, 99, -1] {
        let (mut handler, log) = scripted(vec![Reply::Nothing]);
        let outcome = call(&mut handler, &[(style, b"x")]);
        assert_eq!(outcome.code, PAM_CONV_ERR, "style {style}");
        assert!(log.borrow().is_empty(), "style {style}");
    }
}

#[test]
fn a_cancel_ends_the_step_and_what_was_answered_before_is_wiped_and_freed() {
    let (mut handler, _) = scripted(vec![answer(b"one"), answer(b"two"), Reply::Cancel]);

    let outcome = call(&mut handler, &[(2, b"a"), (1, b"b"), (1, b"c")]);

    assert_eq!(outcome.code, PAM_CONV_ERR);
    assert!(!outcome.handed_over);
    assert_eq!(freed(), 3, "two answers and the array");
}

#[test]
fn a_reply_that_does_not_fit_the_message_is_a_failure() {
    // Nothing to a question.
    let (mut handler, _) = scripted(vec![Reply::Nothing]);
    assert_eq!(call(&mut handler, &[(1, b"Password: ")]).code, PAM_CONV_ERR);
    // An answer to a message that asked nothing.
    let (mut handler, _) = scripted(vec![answer(b"x")]);
    assert_eq!(call(&mut handler, &[(4, b"Hello")]).code, PAM_CONV_ERR);
}

#[test]
fn an_answer_with_a_nul_is_refused_and_not_cut() {
    let (mut handler, _) = scripted(vec![answer(b"ab\0cd")]);

    let outcome = call(&mut handler, &[(1, b"Password: ")]);

    assert_eq!(outcome.code, PAM_CONV_ERR);
    assert!(!outcome.handed_over);
    assert_eq!(freed(), 1, "only the array: no answer was stored");
}

#[test]
fn the_longest_answer_and_an_empty_one_are_handed_over() {
    let long = vec![b'p'; crate::MAX_SECRET];
    let (mut handler, _) = scripted(vec![answer(&long), answer(b"")]);

    let outcome = call(&mut handler, &[(1, b"one"), (2, b"two")]);

    assert_eq!(outcome.code, PAM_SUCCESS);
    assert_eq!(outcome.answers, [Some(long), Some(vec![])]);
}

#[test]
fn nothing_is_handed_over_when_the_step_fails() {
    let (mut handler, _) = scripted(vec![answer(b"one")]);

    let outcome = call(&mut handler, &[(1, b"a"), (99, b"b")]);

    assert!(!outcome.handed_over, "`out` is left null");
}

#[test]
fn a_text_with_no_nul_is_refused_without_reading_past_the_limit() {
    // Exactly the bytes that may be read: Miri and the sanitizer see one more.
    let unterminated = vec![b'a'; MAX_MSG_SIZE + 1].into_boxed_slice();
    let message = PamMessage {
        msg_style: 4,
        msg: unterminated.as_ptr().cast(),
    };
    let pointers = [ptr::from_ref(&message)];
    let (mut handler, log) = scripted(vec![Reply::Nothing]);

    let outcome = run(&mut handler, 1, pointers.as_ptr());

    assert_eq!(outcome.code, PAM_CONV_ERR);
    assert!(log.borrow().is_empty());
}

#[test]
fn every_block_is_wiped_and_freed_whole_the_nul_and_the_array_included() {
    let (mut handler, _) = scripted(vec![answer(b"abc"), answer(b""), Reply::Cancel]);

    call(&mut handler, &[(1, b"a"), (1, b"b"), (1, b"c")]);

    // Each answer with its NUL (an empty one is a block too), then the three entries.
    assert_eq!(freed_sizes(), [4, 1, 3 * size_of::<PamResponse>()]);
}

struct Panics;

impl Conversation for Panics {
    fn ask(&mut self, _: Style, _: &[u8]) -> Reply {
        panic!("the manager broke");
    }
}

#[test]
fn a_panic_does_not_cross_into_pam_and_becomes_a_failure_of_the_conversation() {
    let mut handler: Box<dyn Conversation> = Box::new(Panics);
    let message = PamMessage {
        msg_style: 1,
        msg: c"Password: ".as_ptr(),
    };
    let pointers = [ptr::from_ref(&message)];
    let mut out: *mut PamResponse = ptr::null_mut();
    let appdata = ptr::from_mut(&mut handler).cast::<c_void>();

    // SAFETY: as PAM calls it; this is the entry point that catches the panic.
    let code = unsafe { converse(1, pointers.as_ptr(), &mut out, appdata) };

    assert_eq!(code, PAM_CONV_ERR);
    assert!(out.is_null());
}

#[test]
fn an_answer_for_a_slot_that_is_not_there_or_is_taken_is_a_failure_and_writes_nothing() {
    let mut responses = Responses::new(2, free_with_libc).unwrap();
    assert_eq!(responses.put(0, b"one"), Ok(()));
    // It used to be an assertion, which is a panic inside a call of `libpam`.
    assert_eq!(responses.put(0, b"again"), Err(PAM_CONV_ERR));
    assert_eq!(responses.put(2, b"past"), Err(PAM_CONV_ERR));
    assert_eq!(responses.put(usize::MAX, b"far"), Err(PAM_CONV_ERR));
    assert_eq!(responses.put(1, b"two"), Ok(()));
    // Each answer with its NUL, and the first one as it was put.
    assert_eq!(responses.sizes, [4, 4]);
}
