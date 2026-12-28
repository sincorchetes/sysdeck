//! The environment PAM built, copied out of the memory PAM hands over, which is then wiped and
//! freed (row U9 of `docs/design/pam-binding.md`).
//!
//! `pam_getenvlist` gives a NULL-terminated array of `malloc`'d `NAME=value` strings and says that
//! `libpam` will never free it: the caller does. What modules put there is read as untrusted: how
//! many there are and how long they are is bounded, and an entry that is not `NAME=value` with a
//! plain name is left out. Nothing is left to free whatever is found.

use std::{
    ffi::{CStr, c_char, c_void},
    mem::size_of,
    slice,
};

use crate::{EnvName, Failure, converse::Free, ffi::PAM_SYSTEM_ERR, wipe::wipe};

/// The most entries taken, and the longest entry (`NAME=value`), in bytes. More of either is a
/// failure, not a cut: a session with half its environment is a worse thing than none.
pub const MAX_ENV_ENTRIES: usize = 256;
pub const MAX_ENV_ENTRY: usize = 4096;

/// One variable of the environment of the session. The value is bytes: a module may put anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvVar {
    pub name: EnvName,
    pub value: Vec<u8>,
}

/// Copies the variables out of `list`, then wipes and frees every string and the array, once.
///
/// # Safety
///
/// `list` is what `pam_getenvlist` returned: a non-null array of non-null, NUL-terminated,
/// `malloc`'d strings that ends with a NULL, all owned by the caller and not used again.
// The sums here count what is in memory: the pointers of an array that exists, and the bytes of a
// string that exists with its NUL. They cannot pass what an address can hold, and a sum that
// stopped short of the truth would wipe and free less than what there is.
#[allow(unsafe_code, clippy::arithmetic_side_effects)]
pub(crate) unsafe fn take(list: *mut *mut c_char, free: Free) -> Result<Vec<EnvVar>, Failure> {
    let (mut vars, mut count, mut refused) = (Vec::new(), 0, false);
    loop {
        // SAFETY: the array ends with a NULL, and the loop stops there.
        let entry = unsafe { *list.add(count) };
        if entry.is_null() {
            break;
        }
        // SAFETY: a non-null entry is a NUL-terminated string. Unlike a message of the
        // conversation, which a module writes, `libpam` itself copies these (`_pam_strdup`), and
        // the whole length is needed to wipe and free them.
        let bytes = unsafe { CStr::from_ptr(entry) }.to_bytes();
        if count >= MAX_ENV_ENTRIES || bytes.len() > MAX_ENV_ENTRY {
            refused = true;
        } else {
            vars.extend(split(bytes));
        }
        count += 1;
    }
    for index in 0..count {
        // SAFETY: entry `index` is a non-null string owned by us, not yet freed; it is wiped over
        // its length and its NUL and freed once.
        unsafe {
            let entry = *list.add(index);
            let size = CStr::from_ptr(entry).to_bytes().len() + 1;
            wipe(slice::from_raw_parts_mut(entry.cast::<u8>(), size));
            free(entry.cast::<c_void>(), size);
        }
    }
    let size = (count + 1) * size_of::<*mut c_char>();
    // SAFETY: the array is one block of `count + 1` pointers (the NULL included), owned by us.
    unsafe {
        wipe(slice::from_raw_parts_mut(list.cast::<u8>(), size));
        free(list.cast::<c_void>(), size);
    }
    if refused {
        Err(Failure::unavailable(PAM_SYSTEM_ERR))
    } else {
        Ok(vars)
    }
}

/// `NAME=value` with a plain name, or nothing.
fn split(entry: &[u8]) -> Option<EnvVar> {
    // The name is what is before the first `=`, and the value all that is after it.
    let mut parts = entry.splitn(2, |&byte| byte == b'=');
    let (name, value) = (parts.next()?, parts.next()?);
    let name = std::str::from_utf8(name).ok()?;
    Some(EnvVar {
        name: EnvName::new(name).ok()?,
        value: value.to_vec(),
    })
}

#[cfg(test)]
mod tests;
