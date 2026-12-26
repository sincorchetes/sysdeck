// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a keyboard says, turned into what the program is told.

use wayland_client::protocol::wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use super::keymap;
use super::{KeyboardData, KeyboardHandler, MOST_DELAY, MOST_RATE, RepeatInfo};
use crate::seat::SeatEvents;

impl<D> Dispatch<WlKeyboard, KeyboardData, D> for SeatEvents
where
    D: Dispatch<WlKeyboard, KeyboardData> + KeyboardHandler,
{
    fn event(
        state: &mut D,
        keyboard: &WlKeyboard,
        event: wl_keyboard::Event,
        data: &KeyboardData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use wl_keyboard::Event;
        let seat = data.seat();
        match event {
            Event::Keymap { format, fd, size } => {
                // Only the text format is known; a descriptor of another is closed as it is dropped.
                if matches!(format, WEnum::Value(KeymapFormat::XkbV1))
                    && let Some(text) = keymap::read(fd, size)
                {
                    state.keyboards().set_keymap(keyboard, text);
                }
            }
            Event::Enter { surface, .. } => {
                state.enter(seat, &surface);
            }
            Event::Leave { surface, .. } => {
                state.leave(seat, &surface);
            }
            Event::Key {
                time,
                key,
                state: pressed,
                ..
            } => {
                let Some(event) = state.keyboards().key_event(keyboard, time, key) else {
                    return;
                };
                match pressed {
                    WEnum::Value(KeyState::Pressed) => state.press_key(seat, event),
                    WEnum::Value(KeyState::Released) => state.release_key(seat, event),
                    _ => {}
                }
            }
            Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                let held = (mods_depressed, mods_latched, mods_locked, group);
                if let Some(modifiers) = state.keyboards().modifiers(keyboard, held) {
                    state.update_modifiers(seat, modifiers);
                }
            }
            Event::RepeatInfo { rate, delay } => {
                let info = RepeatInfo {
                    rate: u32::try_from(rate).unwrap_or(0).min(MOST_RATE),
                    delay: u32::try_from(delay).unwrap_or(0).min(MOST_DELAY),
                };
                state.repeat_info(seat, info);
            }
            _ => {}
        }
    }
}
