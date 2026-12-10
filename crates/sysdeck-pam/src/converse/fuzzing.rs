//! The callback under arrays of messages made from arbitrary bytes: for `cargo fuzz` (see
//! `fuzz/`), and for one test so that it does not rot. It checks what must hold for any input:
//! every block is wiped before it is freed, a failure hands nothing to PAM, and a success hands
//! over exactly what the conversation answered. AddressSanitizer sees the rest.
//!
//! A conversation that panics is not here: libFuzzer aborts on any panic, caught or not. A test
//! of the callback covers it.

#![allow(unsafe_code)]

use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    rc::Rc,
};

use super::*;
use crate::MAX_SECRET;

/// The input, read from the front; zeros once it runs out.
struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }

    fn up_to(&mut self, max: usize) -> usize {
        usize::from(u16::from_le_bytes([self.byte(), self.byte()])) % (max + 1)
    }
}

/// An answer, kept as what PAM should be handed for it.
type Answered = Rc<RefCell<Vec<Option<Vec<u8>>>>>;

struct Replies {
    next: std::vec::IntoIter<Reply>,
    answered: Answered,
}

impl Conversation for Replies {
    fn ask(&mut self, _: Style, _: &[u8]) -> Reply {
        let reply = self.next.next().unwrap_or(Reply::Cancel);
        self.answered.borrow_mut().push(match &reply {
            Reply::Answer(secret) => Some(secret.as_bytes().to_vec()),
            _ => None,
        });
        reply
    }
}

struct Message {
    /// A null pointer in the place of the message.
    missing: bool,
    style: c_int,
    /// `None` is a null text.
    text: Option<CString>,
}

/// A message and the reply to it, which fits the message most of the time, so that long arrays
/// reach the end and not only the first refusal.
fn message(input: &mut Input) -> (Message, Reply) {
    let shape = input.byte();
    // -1 to 7: the four styles of PAM and what is around them.
    let style = if shape.is_multiple_of(8) {
        c_int::from(input.byte() % 9) - 1
    } else {
        c_int::from(shape % 4) + 1
    };
    // One byte over the limit and more, and never a NUL inside.
    let length = input.up_to(MAX_MSG_SIZE + 8);
    let text = vec![input.byte().max(1); length];
    let asks = style == PAM_PROMPT_ECHO_OFF || style == PAM_PROMPT_ECHO_ON;
    let choice = input.byte();
    let answers = if choice.is_multiple_of(16) {
        choice & 16 != 0
    } else {
        asks
    };
    let reply = match (answers, choice) {
        (true, _) => {
            let length = input.up_to(MAX_SECRET);
            // A zero here is an answer with a NUL.
            let bytes = vec![input.byte(); length];
            Reply::Answer(Secret::from_bytes(&bytes).expect("no longer than a secret"))
        }
        (false, 32) => Reply::Cancel,
        (false, _) => Reply::Nothing,
    };
    let message = Message {
        missing: shape == 255,
        style,
        text: (shape != 254).then(|| CString::new(text).expect("no NUL")),
    };
    (message, reply)
}

unsafe fn checked_free(block: *mut c_void, size: usize) {
    // SAFETY: the callback passes a live block of `size` bytes, which is freed just below.
    let bytes = unsafe { slice::from_raw_parts(block.cast::<u8>(), size) };
    assert!(bytes.iter().all(|&b| b == 0), "freed before it was wiped");
    // SAFETY: the block came from `calloc` and is not freed twice.
    unsafe { libc::free(block) };
}

/// Calls the callback once with what `data` describes, and gives its code.
pub(crate) fn run(data: &[u8]) -> c_int {
    let mut input = Input(data);
    // -2 to 34: both sides of 1 to 32.
    let num_msg = c_int::from(input.byte() % 37) - 2;
    // Never more than the limit: if the callback reads past it, the sanitizer sees it.
    let slots = usize::try_from(num_msg).unwrap_or(0).min(MAX_NUM_MSG);
    let (messages, replies): (Vec<_>, Vec<_>) = (0..slots).map(|_| message(&mut input)).unzip();
    let structs: Vec<PamMessage> = messages
        .iter()
        .map(|m| PamMessage {
            msg_style: m.style,
            msg: m.text.as_ref().map_or(ptr::null(), |text| text.as_ptr()),
        })
        .collect();
    let pointers: Vec<*const PamMessage> = messages
        .iter()
        .zip(&structs)
        .map(|(m, s)| {
            if m.missing {
                ptr::null()
            } else {
                ptr::from_ref(s)
            }
        })
        .collect();

    let answered = Answered::default();
    let mut conversation: Box<dyn Conversation> = Box::new(Replies {
        next: replies.into_iter(),
        answered: Rc::clone(&answered),
    });
    let appdata = ptr::from_mut(&mut conversation).cast::<c_void>();
    let sentinel = ptr::dangling_mut::<PamResponse>();
    let mut out = sentinel;
    // SAFETY: the pointers are those of live messages (or null, which is checked), as many as
    // the callback may read; `out` can be written and `appdata` is a box nothing else uses.
    let code =
        unsafe { converse_with(checked_free, num_msg, pointers.as_ptr(), &mut out, appdata) };
    if code == PAM_SUCCESS {
        take_as_pam_does(out, &answered.borrow());
    } else {
        assert!(out.is_null(), "a failure hands nothing to PAM");
    }
    code
}

fn take_as_pam_does(out: *mut PamResponse, answered: &[Option<Vec<u8>>]) {
    for (index, expected) in answered.iter().enumerate() {
        // SAFETY: a success hands over an array with an entry for each message, and each message
        // was asked; each entry is null or a C string, freed once here and then the array.
        unsafe {
            let text = (*out.add(index)).resp;
            let got = (!text.is_null()).then(|| CStr::from_ptr(text).to_bytes());
            assert_eq!(got, expected.as_deref());
            libc::free(text.cast());
        }
    }
    // SAFETY: the array came from `calloc` and is freed once.
    unsafe { libc::free(out.cast()) };
}

#[cfg(test)]
mod tests;
