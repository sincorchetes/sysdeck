// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The keymaps and the state of the keyboards. They are made of objects of a C library that cannot be
//! used from two threads, so they are **not** in the data of an object of Wayland (which must be
//! `Send + Sync`) but in a value that the program owns, and the handler asks for it.

use wayland_client::Proxy;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use xkbcommon::xkb::{
    Context, Keycode, Keymap, MOD_NAME_ALT, MOD_NAME_CAPS, MOD_NAME_CTRL, MOD_NAME_LOGO,
    MOD_NAME_NUM, MOD_NAME_SHIFT, STATE_MODS_EFFECTIVE, State,
};

use super::{KeyEvent, Modifiers, keymap};

/// The most keyboards that are kept: one for each seat.
pub const MOST_KEYBOARDS: usize = 8;

/// What the keymap of a keyboard says of what its keys are, and what is pressed.
struct Xkb {
    keymap: Keymap,
    state: State,
}

struct Entry {
    keyboard: WlKeyboard,
    xkb: Option<Xkb>,
}

/// The keyboards of the program. It makes the keys that the compositor says mean something: the symbol
/// of each and the text that it makes, with the modifiers that are held.
#[derive(Default)]
pub struct Keyboards {
    context: Option<Context>,
    entries: Vec<Entry>,
}

impl Keyboards {
    pub fn new() -> Self {
        Self::default()
    }

    /// The entry of a keyboard, made if there is room: the ones whose object is gone are dropped first.
    fn entry(&mut self, keyboard: &WlKeyboard) -> Option<&mut Entry> {
        if !self.entries.iter().any(|entry| entry.keyboard == *keyboard) {
            self.entries.retain(|entry| entry.keyboard.is_alive());
            if self.entries.len() >= MOST_KEYBOARDS {
                return None;
            }
            self.entries.push(Entry {
                keyboard: keyboard.clone(),
                xkb: None,
            });
        }
        self.entries
            .iter_mut()
            .find(|entry| entry.keyboard == *keyboard)
    }

    /// The keymap that this keyboard says. Whether it was one that could be used.
    pub(super) fn set_keymap(&mut self, keyboard: &WlKeyboard, text: String) -> bool {
        if self.context.is_none() {
            self.context = keymap::context();
        }
        let Some(context) = &self.context else {
            return false;
        };
        let Some(keymap) = keymap::compile(context, text) else {
            return false;
        };
        let state = State::new(&keymap);
        if state.get_raw_ptr().is_null() {
            return false;
        }
        match self.entry(keyboard) {
            Some(entry) => {
                entry.xkb = Some(Xkb { keymap, state });
                true
            }
            None => false,
        }
    }

    /// What a key of this keyboard is, with what is held now. Nothing before a keymap was given.
    pub(super) fn key_event(
        &mut self,
        keyboard: &WlKeyboard,
        time: u32,
        raw_code: u32,
    ) -> Option<KeyEvent> {
        let xkb = self.entry(keyboard)?.xkb.as_ref()?;
        // The codes of the compositor are those of evdev; those of xkb are eight above.
        let code = Keycode::new(raw_code.checked_add(8)?);
        let keysym = xkb.state.key_get_one_sym(code);
        let utf8 = char::from_u32(xkb.state.key_get_utf32(code))
            .filter(|letter| *letter != '\0')
            .map(String::from);
        Some(KeyEvent {
            time,
            raw_code,
            keysym,
            utf8,
        })
    }

    /// Whether a key of this keyboard is one that repeats.
    pub fn repeats(&mut self, keyboard: &WlKeyboard, raw_code: u32) -> bool {
        let Some(xkb) = self.entry(keyboard).and_then(|entry| entry.xkb.as_ref()) else {
            return false;
        };
        raw_code
            .checked_add(8)
            .is_some_and(|code| xkb.keymap.key_repeats(Keycode::new(code)))
    }

    /// The modifiers that the compositor says are held, and which they are.
    pub(super) fn modifiers(
        &mut self,
        keyboard: &WlKeyboard,
        held: (u32, u32, u32, u32),
    ) -> Option<Modifiers> {
        let xkb = self.entry(keyboard)?.xkb.as_mut()?;
        xkb.state.update_mask(held.0, held.1, held.2, 0, 0, held.3);
        let active = |name: &str| xkb.state.mod_name_is_active(name, STATE_MODS_EFFECTIVE);
        Some(Modifiers {
            ctrl: active(MOD_NAME_CTRL),
            alt: active(MOD_NAME_ALT),
            shift: active(MOD_NAME_SHIFT),
            caps_lock: active(MOD_NAME_CAPS),
            logo: active(MOD_NAME_LOGO),
            num_lock: active(MOD_NAME_NUM),
        })
    }

    /// How many keyboards are kept.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
