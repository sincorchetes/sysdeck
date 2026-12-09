#![allow(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::CString,
    rc::Rc,
};

use super::*;

thread_local! {
    static FREED: Cell<usize> = const { Cell::new(0) };
}

/// Frees as `free` does, after checking that what is freed was wiped first: a block cannot be read
/// once it is freed, so this is where it has to be looked at.
unsafe fn checked_free(block: *mut c_void, size: usize) {
    // SAFETY: `converse_with` passes a live block of `size` bytes, and it is freed just below.
    let bytes = unsafe { slice::from_raw_parts(block.cast::<u8>(), size) };
    assert!(
        bytes.iter().all(|&b| b == 0),
        "a block was freed before it was wiped"
    );
    FREED.with(|freed| freed.set(freed.get() + 1));
    // SAFETY: the block came from `calloc` and is not freed twice.
    unsafe { libc::free(block) };
}

fn freed() -> usize {
    FREED.with(Cell::get)
}

type Log = Rc<RefCell<Vec<(Style, Vec<u8>)>>>;

/// Answers each message with the next reply, and records what it was asked.
struct Scripted {
    replies: VecDeque<Reply>,
    log: Log,
}

impl Conversation for Scripted {
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply {
        self.log.borrow_mut().push((style, text.to_vec()));
        self.replies.pop_front().unwrap_or(Reply::Cancel)
    }
}

fn scripted(replies: Vec<Reply>) -> (Box<dyn Conversation>, Log) {
    let log = Log::default();
    (
        Box::new(Scripted {
            replies: replies.into(),
            log: Rc::clone(&log),
        }),
        log,
    )
}

fn answer(bytes: &[u8]) -> Reply {
    Reply::Answer(Secret::from_bytes(bytes).unwrap())
}

struct Outcome {
    code: c_int,
    /// The answer to each message; empty when PAM was handed nothing.
    answers: Vec<Option<Vec<u8>>>,
    handed_over: bool,
}

/// Calls the callback as PAM would, with these messages, and reads and frees what it hands over.
fn call(handler: &mut Box<dyn Conversation>, messages: &[(c_int, &[u8])]) -> Outcome {
    let texts: Vec<CString> = messages
        .iter()
        .map(|(_, t)| CString::new(*t).unwrap())
        .collect();
    let structs: Vec<PamMessage> = messages
        .iter()
        .zip(&texts)
        .map(|((style, _), text)| PamMessage {
            msg_style: *style,
            msg: text.as_ptr(),
        })
        .collect();
    let pointers: Vec<*const PamMessage> = structs.iter().map(ptr::from_ref).collect();
    run(
        handler,
        c_int::try_from(messages.len()).unwrap(),
        pointers.as_ptr(),
    )
}

fn run(
    handler: &mut Box<dyn Conversation>,
    count: c_int,
    pointers: *const *const PamMessage,
) -> Outcome {
    FREED.with(|freed| freed.set(0));
    let sentinel = ptr::dangling_mut::<PamResponse>();
    let mut out = sentinel;
    let appdata = ptr::from_mut(handler).cast::<c_void>();
    // SAFETY: the pointers are those of live messages, `out` can be written and `appdata` is a
    // box nothing else uses.
    let code = unsafe { converse_with(checked_free, count, pointers, &mut out, appdata) };
    let handed_over = out != sentinel;
    let mut answers = vec![];
    if handed_over {
        for index in 0..usize::try_from(count).unwrap() {
            // SAFETY: PAM was handed an array of `count` answers, each null or a C string; this
            // frees them as PAM does.
            unsafe {
                let slot = out.add(index);
                let text = (*slot).resp;
                answers.push((!text.is_null()).then(|| CStr::from_ptr(text).to_bytes().to_vec()));
                libc::free(text.cast());
            }
        }
        // SAFETY: the array came from `calloc` and is freed once.
        unsafe { libc::free(out.cast()) };
    }
    Outcome {
        code,
        answers,
        handed_over,
    }
}

#[test]
fn a_question_is_answered_and_the_answer_is_handed_over_as_a_c_string() {
    let (mut handler, log) = scripted(vec![answer(b"hunter2")]);

    let outcome = call(&mut handler, &[(1, b"Password: ")]);

    assert_eq!(outcome.code, PAM_SUCCESS);
    assert_eq!(outcome.answers, [Some(b"hunter2".to_vec())]);
    assert_eq!(*log.borrow(), [(Style::Hidden, b"Password: ".to_vec())]);
    assert_eq!(freed(), 0, "what PAM owns is not freed here");
}

#[test]
fn each_style_reaches_the_conversation_as_its_own_and_in_order() {
    let replies = vec![
        answer(b"ana"),
        Reply::Nothing,
        answer(b"123456"),
        Reply::Nothing,
    ];
    let (mut handler, log) = scripted(replies);

    let outcome = call(
        &mut handler,
        &[
            (2, b"login: "),
            (4, b"Welcome"),
            (1, b"Code: "),
            (3, b"Careful"),
        ],
    );

    assert_eq!(outcome.code, PAM_SUCCESS);
    assert_eq!(
        outcome.answers,
        [Some(b"ana".to_vec()), None, Some(b"123456".to_vec()), None]
    );
    let styles: Vec<Style> = log.borrow().iter().map(|(style, _)| *style).collect();
    assert_eq!(
        styles,
        [Style::Visible, Style::Info, Style::Hidden, Style::Error]
    );
}

#[test]
fn text_that_is_not_utf8_reaches_the_conversation_whole() {
    let (mut handler, log) = scripted(vec![Reply::Nothing]);

    call(&mut handler, &[(4, &[0xFF, 0xFE, b'x'])]);

    assert_eq!(log.borrow()[0].1, [0xFF, 0xFE, b'x']);
}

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

    assert!(!outcome.handed_over, "`out` keeps what PAM had put there");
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
