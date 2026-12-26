// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use super::*;

fn bytes(numbers: &[u64]) -> Vec<u8> {
    numbers
        .iter()
        .flat_map(|number| number.to_ne_bytes())
        .collect()
}

#[test]
fn modifiers_are_read_in_order() {
    assert_eq!(modifiers_of(&bytes(&[0, 7, u64::MAX])), [0, 7, u64::MAX]);
    assert!(modifiers_of(&[]).is_empty());
}

#[test]
fn a_list_that_is_not_whole_numbers_is_none() {
    let mut broken = bytes(&[1, 2]);
    broken.pop();
    assert!(modifiers_of(&broken).is_empty());
}

#[test]
fn modifiers_stop_at_the_most() {
    let many = vec![9u64; MOST_MODIFIERS + 50];
    assert_eq!(modifiers_of(&bytes(&many)).len(), MOST_MODIFIERS);
}

#[test]
fn a_device_is_eight_bytes_or_nothing() {
    assert_eq!(device_of(&226u64.to_ne_bytes()), Some(226));
    assert_eq!(device_of(&[1, 2, 3]), None);
    assert_eq!(device_of(&[]), None);
    assert_eq!(device_of(&[0; 9]), None);
}
