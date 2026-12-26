// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The reading of a keymap and the context that compiles it, tried by themselves.

use std::fs::File;
use std::io::Write;
use std::os::fd::OwnedFd;

use rustix::fs::{MemfdFlags, memfd_create};

use super::super::keymap::{self, MOST_KEYMAP};
use super::*;

/// A file in memory with these bytes, as the compositor gives a keymap.
fn file_of(bytes: &[u8]) -> OwnedFd {
    let fd = memfd_create("keymap", MemfdFlags::CLOEXEC).unwrap();
    File::from(fd.try_clone().unwrap())
        .write_all(bytes)
        .unwrap();
    fd
}

#[test]
fn the_most_that_is_read_is_a_mebibyte() {
    assert_eq!(MOST_KEYMAP, 1_048_576);
}

#[test]
fn a_keymap_of_exactly_the_most_is_read_and_one_byte_more_is_not() {
    let exact = vec![b'x'; MOST_KEYMAP];
    let size = u32::try_from(MOST_KEYMAP).unwrap();
    assert_eq!(
        keymap::read(file_of(&exact), size).map(|text| text.len()),
        Some(MOST_KEYMAP)
    );
    let more = vec![b'x'; MOST_KEYMAP + 1];
    assert!(keymap::read(file_of(&more), size + 1).is_none());
}

#[test]
fn the_ending_zero_is_taken_off_once_and_a_second_one_is_a_zero_inside() {
    assert_eq!(keymap::read(file_of(b"abc\0"), 4).as_deref(), Some("abc"));
    assert_eq!(keymap::read(file_of(b"abc"), 3).as_deref(), Some("abc"));
    assert!(keymap::read(file_of(b"abc\0\0"), 5).is_none());
    assert!(keymap::read(file_of(b"a\0c"), 3).is_none());
    assert!(keymap::read(file_of(b"abc"), 10).is_none());
    assert!(keymap::read(file_of(b""), 0).is_none());
}

#[test]
fn the_context_reads_no_files_and_no_variables() {
    let context = keymap::context().expect("a context");
    assert_eq!(context.include_paths().count(), 0);
}

#[test]
fn a_keymap_with_a_zero_in_its_text_is_not_compiled() {
    let context = keymap::context().expect("a context");
    assert!(keymap::compile(&context, "a\0b".to_owned()).is_none());
    assert!(keymap::compile(&context, KEYMAP.to_owned()).is_some());
}

#[test]
fn nobody_has_a_keyboard_before_one_is_asked_for() {
    let keyboards = Keyboards::new();
    assert!(keyboards.is_empty());
    assert_eq!(keyboards.len(), 0);
}
