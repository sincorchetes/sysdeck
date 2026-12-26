// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The keymap that the compositor gives, read and compiled with care: it comes from outside, it is
//! parsed by C code, and the wrapper of that code panics on a byte that is zero inside it
//! (`docs/design/wayland-client.md`, "The keyboard").

use std::fs::File;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;

use xkbcommon::xkb::{
    CONTEXT_NO_DEFAULT_INCLUDES, CONTEXT_NO_ENVIRONMENT_NAMES, Context, KEYMAP_COMPILE_NO_FLAGS,
    KEYMAP_FORMAT_TEXT_V1, Keymap,
};

/// The most bytes of a keymap that are read: they are some hundreds of kilobytes at most.
pub const MOST_KEYMAP: usize = 1024 * 1024;

/// The text of the keymap in `fd`, which is `size` bytes (the last is the zero that ends it).
/// Nothing if it is empty, bigger than `MOST_KEYMAP`, short of what it says, has a zero anywhere but at
/// the end, or is not text.
pub(super) fn read(fd: OwnedFd, size: u32) -> Option<String> {
    let size = usize::try_from(size).ok()?;
    if size == 0 || size > MOST_KEYMAP {
        return None;
    }
    let mut bytes = vec![0; size];
    // From the start, whatever the file position is.
    File::from(fd).read_exact_at(&mut bytes, 0).ok()?;
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// A context that reads no files and no variables of the environment: a keymap that the compositor
/// gives is whole, and has nothing to include.
pub(super) fn context() -> Option<Context> {
    let context = Context::new(CONTEXT_NO_DEFAULT_INCLUDES | CONTEXT_NO_ENVIRONMENT_NAMES);
    // The library says that it could not make one with a null that the wrapper does not look at.
    (!context.get_raw_ptr().is_null()).then_some(context)
}

/// The keymap that `text` says, if it is one.
pub(super) fn compile(context: &Context, text: String) -> Option<Keymap> {
    // The wrapper does `CString::new(..).unwrap()`: a zero inside would be a panic, so none gets there.
    if text.contains('\0') {
        return None;
    }
    let keymap = Keymap::new_from_string(
        context,
        text,
        KEYMAP_FORMAT_TEXT_V1,
        KEYMAP_COMPILE_NO_FLAGS,
    )?;
    (!keymap.get_raw_ptr().is_null()).then_some(keymap)
}
