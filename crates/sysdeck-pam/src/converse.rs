//! The callback PAM calls with its questions, and the memory it answers in.
//!
//! This is rows U3 to U7 of `docs/design/pam-binding.md`. PAM calls [`converse`] in the middle of
//! a step with an array of messages and wants an array of answers back, allocated with `malloc` so
//! that it can free them. Everything that arrives is checked before it is used, and everything
//! allocated is **wiped and freed** on every way out but success, in the destructor of
//! [`Responses`], so it also happens when the manager's code panics.
//!
//! Nothing here calls PAM, so it is tested by calling it by hand.

use std::{
    ffi::{c_char, c_int, c_void},
    mem::{offset_of, size_of},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
};

use crate::{
    Conversation, Reply, Secret, Style,
    ffi::{
        MAX_MSG_SIZE, MAX_NUM_MSG, PAM_BUF_ERR, PAM_CONV_ERR, PAM_ERROR_MSG, PAM_PROMPT_ECHO_OFF,
        PAM_PROMPT_ECHO_ON, PAM_SUCCESS, PAM_TEXT_INFO,
    },
    wipe::wipe,
};

#[cfg(not(target_os = "linux"))]
compile_error!("sysdeck-pam is the binding to Linux-PAM and needs Linux");
#[cfg(not(target_pointer_width = "64"))]
compile_error!("the layouts of sysdeck-pam were checked for 64-bit targets only");
// A panic is caught at the callback, and the answers are wiped as it unwinds. A build that aborts
// instead, set from anywhere, would skip both.
#[cfg(not(panic = "unwind"))]
compile_error!("sysdeck-pam wipes passwords while unwinding and needs panic = \"unwind\"");

/// `struct pam_message`: `{ int msg_style; const char *msg; }`.
#[repr(C)]
pub(crate) struct PamMessage {
    pub msg_style: c_int,
    pub msg: *const c_char,
}

/// `struct pam_response`: `{ char *resp; int resp_retcode; }`, the second "currently unused".
#[repr(C)]
#[allow(
    dead_code,
    reason = "resp_retcode is part of the C layout and is read by PAM"
)]
pub(crate) struct PamResponse {
    pub resp: *mut c_char,
    pub resp_retcode: c_int,
}

/// The function PAM calls. `msg` is an **array of pointers** to messages, not a pointer to an
/// array.
pub(crate) type ConversationFn = unsafe extern "C" fn(
    c_int,
    *const *const PamMessage,
    *mut *mut PamResponse,
    *mut c_void,
) -> c_int;

/// `struct pam_conv`: `{ int (*conv)(...); void *appdata_ptr; }`.
#[repr(C)]
#[allow(
    dead_code,
    reason = "the fields are part of the C layout and are read by PAM"
)]
pub(crate) struct PamConv {
    pub conv: Option<ConversationFn>,
    pub appdata_ptr: *mut c_void,
}

// A wrong declaration is the one mistake no compiler sees, so what the C ABI will lay out is
// asserted here; the test that compiles the C header checks it against the real library.
const _: () = {
    assert!(size_of::<PamMessage>() == 16 && offset_of!(PamMessage, msg) == 8);
    assert!(size_of::<PamResponse>() == 16 && offset_of!(PamResponse, resp_retcode) == 8);
    assert!(size_of::<PamConv>() == 16 && offset_of!(PamConv, appdata_ptr) == 8);
};

/// Frees a block of `size` bytes. The size is for the tests, which check that the block was wiped.
pub(crate) type Free = unsafe fn(*mut c_void, usize);

#[allow(unsafe_code)]
pub(crate) unsafe fn free_with_libc(block: *mut c_void, _size: usize) {
    // SAFETY: `block` came from `calloc` and has not been freed (`Responses` frees each once).
    unsafe { libc::free(block) };
}

/// The array of answers, and what each answer points to. If it is not handed to PAM it wipes and
/// frees all of it when dropped; handing it over (`into_raw`) gives the ownership to PAM, which
/// frees it (`_pam_drop_reply`).
struct Responses {
    /// `calloc`'d, `sizes.len()` entries. Null once handed over.
    array: *mut PamResponse,
    /// How many bytes each answer takes, 0 for no answer.
    sizes: Vec<usize>,
    free: Free,
}

impl Responses {
    #[allow(unsafe_code)]
    fn new(count: usize, free: Free) -> Option<Self> {
        // SAFETY: `calloc` has no precondition. A null result is the failure, handled below. At
        // most 32 entries of 16 bytes, so the product cannot overflow.
        let array = unsafe { libc::calloc(count, size_of::<PamResponse>()) }.cast::<PamResponse>();
        (!array.is_null()).then(|| Self {
            array,
            sizes: vec![0; count],
            free,
        })
    }

    /// Stores `answer` as the answer to message `index`, in a block of its own that ends in a NUL.
    #[allow(unsafe_code)]
    fn put(&mut self, index: usize, answer: &[u8]) -> Result<(), c_int> {
        // The slot is inside the array and has no answer yet: the callback asks for each index
        // once. One that is not is a mistake of ours, and is a failure of the conversation, not
        // a write outside the array.
        if self.sizes.get(index) != Some(&0) {
            return Err(PAM_CONV_ERR);
        }
        let size = answer.len().checked_add(1).ok_or(PAM_BUF_ERR)?;
        // SAFETY: `calloc` has no precondition; a null result is handled.
        let text = unsafe { libc::calloc(size, 1) }.cast::<c_char>();
        if text.is_null() {
            return Err(PAM_BUF_ERR);
        }
        // SAFETY: `text` is a new block of `size` bytes, so it has room for `answer` and the NUL
        // that `calloc` zeroed; the two blocks cannot overlap, one is new. `index` is inside the
        // array (checked above), so the slot is valid for a write.
        unsafe {
            ptr::copy_nonoverlapping(answer.as_ptr(), text.cast::<u8>(), answer.len());
            (*self.array.add(index)).resp = text;
        }
        if let Some(slot) = self.sizes.get_mut(index) {
            *slot = size;
        }
        Ok(())
    }

    /// The array, for PAM to own. This is not freed here any more.
    fn into_raw(mut self) -> *mut PamResponse {
        std::mem::replace(&mut self.array, ptr::null_mut())
    }
}

impl Drop for Responses {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if self.array.is_null() {
            return;
        }
        for (index, &size) in self.sizes.iter().enumerate().filter(|(_, size)| **size > 0) {
            // SAFETY: the slot is inside the array. `resp` was set by `put` to a block of `size`
            // bytes that nobody else owns: the array was not handed to PAM, or it would be null.
            unsafe {
                let text = (*self.array.add(index)).resp.cast::<c_void>();
                wipe(slice::from_raw_parts_mut(text.cast::<u8>(), size));
                (self.free)(text, size);
            }
        }
        // The product is the one `calloc` was given in `new`, which did not overflow.
        let bytes = self.sizes.len().saturating_mul(size_of::<PamResponse>());
        // SAFETY: the array is a block of exactly `bytes` bytes that nobody else owns.
        unsafe {
            wipe(slice::from_raw_parts_mut(self.array.cast::<u8>(), bytes));
            (self.free)(self.array.cast::<c_void>(), bytes);
        }
    }
}

/// What PAM calls. A panic of the manager's code does not cross into C: it becomes a failure of
/// the conversation, and the destructor of the answers has run by then.
///
/// # Safety
///
/// As PAM calls it: `msg` points to `num_msg` pointers to messages that are valid for the call,
/// each message's text is NUL-terminated, `out` can be written, and `appdata` is the pointer given
/// to `pam_start`, which is a `Box<dyn Conversation>` that nothing else is using.
#[allow(unsafe_code)]
pub(crate) unsafe extern "C" fn converse(
    num_msg: c_int,
    msg: *const *const PamMessage,
    out: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int {
    // SAFETY: the same conditions, passed on.
    let call = || unsafe { converse_with(free_with_libc, num_msg, msg, out, appdata) };
    catch_unwind(AssertUnwindSafe(call)).unwrap_or(PAM_CONV_ERR)
}

/// [`converse`] with the way to free given, so that a test can look at what is freed.
#[allow(unsafe_code)]
unsafe fn converse_with(
    free: Free,
    num_msg: c_int,
    msg: *const *const PamMessage,
    out: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int {
    if out.is_null() {
        return PAM_CONV_ERR;
    }
    // Null before anything else, so that no failure leaves PAM with a pointer that was not ours.
    // SAFETY: `out` is non-null, and PAM gives the address of a pointer to be written.
    unsafe { *out = ptr::null_mut() };
    let count = match usize::try_from(num_msg) {
        Ok(count) if (1..=MAX_NUM_MSG).contains(&count) => count,
        _ => return PAM_CONV_ERR,
    };
    if msg.is_null() || appdata.is_null() {
        return PAM_CONV_ERR;
    }
    // SAFETY: `appdata` is the pointer that `start` made from a box the login owns, and only this
    // callback uses it, during a call of PAM made through `&mut` of that login, in one thread: no
    // other reference to the box exists while this one does.
    let conversation = unsafe { &mut *appdata.cast::<Box<dyn Conversation>>() };
    let Some(mut responses) = Responses::new(count, free) else {
        return PAM_BUF_ERR;
    };
    for index in 0..count {
        // SAFETY: `msg` is non-null and holds `count` pointers, as PAM's contract says.
        let message = unsafe { *msg.add(index) };
        // SAFETY: passed on; the message pointer is checked for null inside.
        let answer = match unsafe { ask_one(&mut **conversation, message) } {
            Ok(answer) => answer,
            Err(code) => return code,
        };
        if let Some(secret) = answer {
            // A NUL would cut the answer short in C: refused, not cut.
            if secret.as_bytes().contains(&0) {
                return PAM_CONV_ERR;
            }
            if let Err(code) = responses.put(index, secret.as_bytes()) {
                return code;
            }
        }
    }
    // SAFETY: `out` is non-null, and PAM gives the address of a pointer it will read next.
    unsafe { *out = responses.into_raw() };
    PAM_SUCCESS
}

/// One message to the conversation: the answer if it asked, `None` if it only told.
#[allow(unsafe_code)]
unsafe fn ask_one(
    conversation: &mut dyn Conversation,
    message: *const PamMessage,
) -> Result<Option<Secret>, c_int> {
    if message.is_null() {
        return Err(PAM_CONV_ERR);
    }
    // SAFETY: non-null, and valid for the call by PAM's contract.
    let (msg_style, msg) = unsafe { ((*message).msg_style, (*message).msg) };
    let style = match msg_style {
        PAM_PROMPT_ECHO_OFF => Style::Hidden,
        PAM_PROMPT_ECHO_ON => Style::Visible,
        PAM_ERROR_MSG => Style::Error,
        PAM_TEXT_INFO => Style::Info,
        _ => return Err(PAM_CONV_ERR),
    };
    if msg.is_null() {
        return Err(PAM_CONV_ERR);
    }
    // SAFETY: PAM guarantees a NUL-terminated string.
    let text = unsafe { bounded_text(msg) }.ok_or(PAM_CONV_ERR)?;
    match (conversation.ask(style, text), style.asks()) {
        (Reply::Answer(secret), true) => Ok(Some(secret)),
        (Reply::Nothing, false) => Ok(None),
        // A cancel, or a reply that does not fit the message (an answer to a mere message is
        // dropped, so wiped).
        _ => Err(PAM_CONV_ERR),
    }
}

/// The bytes of `text` before its NUL, or `None` if there is none in the first
/// [`MAX_MSG_SIZE`] + 1: a module that forgot it is not read on until the process dies.
///
/// # Safety
///
/// `text` is readable up to its NUL, or for [`MAX_MSG_SIZE`] + 1 bytes, and lives for `'a`.
#[allow(unsafe_code)]
unsafe fn bounded_text<'a>(text: *const c_char) -> Option<&'a [u8]> {
    // SAFETY: each byte is read only if none before it was the NUL.
    let length = (0..=MAX_MSG_SIZE).find(|&at| unsafe { *text.add(at) } == 0)?;
    // SAFETY: these `length` bytes were just read.
    Some(unsafe { slice::from_raw_parts(text.cast::<u8>(), length) })
}

#[cfg(any(fuzzing, test))]
pub(crate) mod fuzzing;
#[cfg(test)]
mod happy_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod support;
