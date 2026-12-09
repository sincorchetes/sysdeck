#![allow(unsafe_code)]

use std::ptr;

use super::*;
use crate::testing::{checked_free, forget_frees, freed};

/// A list as `pam_getenvlist` gives it: an array of `malloc`'d strings that ends with a NULL.
fn list(entries: &[&[u8]]) -> *mut *mut c_char {
    // SAFETY: `calloc` has no precondition; the writes are inside the blocks it returns, which
    // are one pointer longer than the entries and one byte longer than each string.
    unsafe {
        let array = libc::calloc(entries.len() + 1, size_of::<*mut c_char>()).cast::<*mut c_char>();
        for (index, entry) in entries.iter().enumerate() {
            let text = libc::calloc(entry.len() + 1, 1).cast::<u8>();
            ptr::copy_nonoverlapping(entry.as_ptr(), text, entry.len());
            *array.add(index) = text.cast::<c_char>();
        }
        array
    }
}

fn taken(entries: &[&[u8]]) -> Result<Vec<EnvVar>, Failure> {
    forget_frees();
    // SAFETY: `list` builds what `take` asks for.
    unsafe { take(list(entries), checked_free) }
}

fn var(name: &str, value: &[u8]) -> EnvVar {
    EnvVar {
        name: EnvName::new(name).unwrap(),
        value: value.to_vec(),
    }
}

#[test]
fn the_variables_are_copied_in_order() {
    let vars = taken(&[b"XDG_SEAT=seat0", b"XDG_VTNR=3", b"EMPTY="]).unwrap();

    assert_eq!(
        vars,
        [
            var("XDG_SEAT", b"seat0"),
            var("XDG_VTNR", b"3"),
            var("EMPTY", b"")
        ]
    );
}

#[test]
fn every_string_and_the_array_are_wiped_and_freed_once() {
    taken(&[b"A=1", b"B=2"]).unwrap();
    assert_eq!(freed(), 3, "two strings and the array");

    // The wipe is checked inside `checked_free`, before each release.
    taken(&[]).unwrap();
    assert_eq!(freed(), 1, "an empty environment is the array and its NULL");
}

#[test]
fn an_empty_environment_is_no_variables() {
    assert!(taken(&[]).unwrap().is_empty());
}

#[test]
fn an_entry_that_is_not_a_variable_is_left_out_and_the_rest_are_kept() {
    let vars = taken(&[
        b"NO_EQUALS",
        b"1STARTS_WITH_A_DIGIT=x",
        b"HAS SPACE=x",
        b"=no name",
        b"\xFF\xFE=bad name",
        b"GOOD=yes",
    ])
    .unwrap();

    assert_eq!(vars, [var("GOOD", b"yes")]);
    assert_eq!(freed(), 7, "all six strings and the array, kept or not");
}

#[test]
fn a_value_is_bytes_and_keeps_an_equals_sign() {
    let vars = taken(&[b"A=x=y", b"B=\xFF\xFE"]).unwrap();

    assert_eq!(vars, [var("A", b"x=y"), var("B", b"\xFF\xFE")]);
}

#[test]
fn an_entry_of_the_limit_is_taken_and_one_byte_more_is_a_failure_that_still_frees_all() {
    let value = vec![b'v'; MAX_ENV_ENTRY - b"A=".len()];
    let fits = [b"A=".as_slice(), value.as_slice()].concat();
    assert_eq!(taken(&[fits.as_slice()]).unwrap().len(), 1);

    let too_long = [fits.as_slice(), b"v".as_slice()].concat();
    let failure = taken(&[too_long.as_slice(), b"B=1"]).unwrap_err();

    assert_eq!(failure.code(), PAM_SYSTEM_ERR);
    assert_eq!(freed(), 3, "both strings and the array, though it failed");
}

#[test]
fn as_many_entries_as_the_limit_are_taken_and_one_more_is_a_failure_that_still_frees_all() {
    let entries: Vec<Vec<u8>> = (0..=MAX_ENV_ENTRIES)
        .map(|i| format!("V{i}=x").into_bytes())
        .collect();
    let slices: Vec<&[u8]> = entries.iter().map(Vec::as_slice).collect();

    assert_eq!(
        taken(&slices[..MAX_ENV_ENTRIES]).unwrap().len(),
        MAX_ENV_ENTRIES
    );

    let failure = taken(&slices).unwrap_err();
    assert_eq!(failure.code(), PAM_SYSTEM_ERR);
    assert_eq!(freed(), MAX_ENV_ENTRIES + 2, "every string and the array");
}
