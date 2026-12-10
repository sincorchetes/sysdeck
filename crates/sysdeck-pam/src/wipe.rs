//! Overwriting memory in a way the compiler may not remove.
//!
//! A plain loop of `*byte = 0` over a buffer that is about to be freed is a dead store, and the
//! optimizer is allowed to drop it. A volatile write is not: it has to happen. Linux-PAM's own
//! header warns that its simple overwrite macros "do not reliable override the memory".

use std::sync::atomic::{Ordering, compiler_fence};

/// Sets every byte of `buffer` to zero, and does not let the writes be reordered past what
/// follows (the free of the buffer).
#[allow(unsafe_code)]
pub(crate) fn wipe(buffer: &mut [u8]) {
    for byte in buffer.iter_mut() {
        // SAFETY: `byte` comes from a mutable slice, so it is a valid, aligned and exclusive
        // pointer to one `u8`; a volatile write of a `u8` to it has no other requirement.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
    #[cfg(test)]
    WIPED.set(WIPED.get() + buffer.len());
}

#[cfg(test)]
thread_local! {
    /// The bytes wiped by this thread, for what is freed right after and cannot be looked at.
    pub(crate) static WIPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;
