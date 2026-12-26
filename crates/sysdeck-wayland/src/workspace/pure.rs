// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use wayland_client::WEnum;
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::State;

use super::Status;
use super::events::status_of;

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
