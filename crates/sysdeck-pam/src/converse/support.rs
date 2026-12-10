#![allow(unsafe_code)]

use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::{CStr, CString},
    rc::Rc,
};

use super::*;
use crate::testing::{checked_free, forget_frees};

pub(super) type Log = Rc<RefCell<Vec<(Style, Vec<u8>)>>>;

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

pub(super) fn scripted(replies: Vec<Reply>) -> (Box<dyn Conversation>, Log) {
    let log = Log::default();
    (
        Box::new(Scripted {
            replies: replies.into(),
            log: Rc::clone(&log),
        }),
        log,
    )
}

pub(super) fn answer(bytes: &[u8]) -> Reply {
    Reply::Answer(Secret::from_bytes(bytes).unwrap())
}

pub(super) struct Outcome {
    pub(super) code: c_int,
    /// The answer to each message; empty when PAM was handed nothing.
    pub(super) answers: Vec<Option<Vec<u8>>>,
    pub(super) handed_over: bool,
}

/// Calls the callback as PAM would, with these messages, and reads and frees what it hands over.
pub(super) fn call(handler: &mut Box<dyn Conversation>, messages: &[(c_int, &[u8])]) -> Outcome {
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

pub(super) fn run(
    handler: &mut Box<dyn Conversation>,
    count: c_int,
    pointers: *const *const PamMessage,
) -> Outcome {
    forget_frees();
    let sentinel = ptr::dangling_mut::<PamResponse>();
    let mut out = sentinel;
    let appdata = ptr::from_mut(handler).cast::<c_void>();
    // SAFETY: the pointers are those of live messages, `out` can be written and `appdata` is a
    // box nothing else uses.
    let code = unsafe { converse_with(checked_free, count, pointers, &mut out, appdata) };
    // The callback nulls it first, so the sentinel never survives a call.
    assert_ne!(out, sentinel, "`out` was not written");
    let handed_over = !out.is_null();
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
