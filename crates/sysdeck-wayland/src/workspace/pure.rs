// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use wayland_client::WEnum;
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::State;

use super::Status;
use super::events::{cut, status_of};

#[test]
fn a_name_is_cut_at_the_end_of_the_last_letter_that_fits() {
    assert_eq!(cut("abc".into(), 255), "abc");
    assert_eq!(cut("abcdef".into(), 3), "abc");
    assert_eq!(cut("aéb".into(), 2), "a");
    assert_eq!(cut("aéb".into(), 3), "aé");
    assert_eq!(cut("é".into(), 1), "");
    assert_eq!(cut(String::new(), 4), "");
    assert_eq!(cut("abc".into(), 0), "");
}

#[test]
fn the_bits_of_a_state_are_told_and_unknown_ones_are_left_out() {
    let all = status_of(WEnum::Value(State::Active | State::Urgent | State::Hidden));
    assert!(all.active && all.urgent && all.hidden);
    assert_eq!(status_of(WEnum::Value(State::empty())), Status::default());
    // A bit of a later version, next to the known `Urgent`.
    let later = status_of(WEnum::Unknown(0b1_0010));
    assert_eq!(
        later,
        Status {
            active: false,
            urgent: true,
            hidden: false
        }
    );
}
