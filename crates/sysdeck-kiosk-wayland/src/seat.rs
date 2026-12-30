//! `wl_seat`: a keyboard and nothing else. The keys come from the machine (`Kiosk::key`), the
//! keymap is the one that the machine has, and the window that is shown has the focus.

use std::io::Write;
use std::os::fd::{AsFd, AsRawFd};

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use wayland_server::protocol::{
    wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
    wl_seat::{self, Capability, WlSeat},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};
use xkbcommon::xkb;

use super::{Kiosk, Refused, State};

/// How a key that is held is repeated, which the client does itself: keys a second, and the wait
/// in milliseconds before the first.
const REPEAT_RATE: i32 = 25;
const REPEAT_DELAY: i32 = 600;

/// The most that a keymap may be.
const MOST_KEYMAP: usize = 1 << 20;

/// A file in memory with `bytes` in it that nobody can change, and that is open for reading only: what the
/// client is given. The seals stop a change of the file for as long as it exists, and the descriptor that is
/// reopened with no right to write is what a mandatory access control reads when a descriptor arrives (a
/// descriptor that could write needs the right to write the file to be received at all).
pub(crate) fn sealed_copy(bytes: &[u8]) -> std::io::Result<std::fs::File> {
    let mut file = std::fs::File::from(
        memfd_create(
            "sysdeck-keymap",
            MemfdFlags::CLOEXEC.union(MemfdFlags::ALLOW_SEALING),
        )
        .map_err(std::io::Error::from)?,
    );
    file.write_all(bytes)?;
    // Written as a union of flags that are named, not as `|` between them: the bits are disjoint, so a `^` would
    // be the same thing, and the check of the seals (in the tests) is what says that each one is there.
    let seals = [
        SealFlags::SEAL,
        SealFlags::SHRINK,
        SealFlags::GROW,
        SealFlags::WRITE,
    ]
    .into_iter()
    .fold(SealFlags::empty(), SealFlags::union);
    fcntl_add_seals(&file, seals).map_err(std::io::Error::from)?;
    // The same file, open for reading: the descriptor with the right to write is dropped on return.
    std::fs::File::open(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// The keymap of the machine, as the file that the client reads and as the state that follows the
/// keys.
pub struct Keys {
    file: std::fs::File,
    size: u32,
    keymap: xkb::Keymap,
    state: xkb::State,
    /// The console is another's: no key is for the window, and the window holds none.
    blurred: bool,
}

impl Keys {
    /// The keymap that the text says. The client is given the text with the zero that ends it.
    pub fn new(text: &str) -> Result<Self, Refused> {
        if text.len() >= MOST_KEYMAP {
            return Err(Refused::Keymap);
        }
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_string(
            &context,
            text.to_owned(),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or(Refused::Keymap)?;
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        let file = sealed_copy(&bytes).map_err(Refused::Io)?;
        Ok(Self {
            file,
            size: u32::try_from(bytes.len()).map_err(|_| Refused::Keymap)?,
            state: xkb::State::new(&keymap),
            keymap,
            blurred: false,
        })
    }

    /// No key is held and no modifier is on: the state of a keyboard that nobody has touched.
    fn release_all(&mut self) {
        self.state = xkb::State::new(&self.keymap);
    }
}

impl Kiosk {
    /// The console went to another: the window is told that the keyboard left it (a client lets go of the keys
    /// that it holds and stops repeating them when it hears that), and what the machine keeps of the keys
    /// that were down is forgotten. Nothing the keys do from now on reaches the window until `focus_keyboard`.
    /// Without it, a modifier that was down when the console went (`Ctrl+Alt+F2` is typed with two) would stay
    /// down for the client, whose release goes to the console that has the keyboard now.
    pub fn blur_keyboard(&mut self) {
        self.state.blur();
        let _ = self.display.flush_clients();
    }

    /// The console is back: the keyboard enters the window again, with no key down.
    pub fn focus_keyboard(&mut self) {
        self.state.refocus();
        let _ = self.display.flush_clients();
    }
}

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlSeat>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let seat = data.init(new, ());
        seat.capabilities(Capability::Keyboard);
        if seat.version() >= 2 {
            seat.name("seat0".to_owned());
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        seat: &WlSeat,
        request: wl_seat::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_seat::Request::GetKeyboard { id } => {
                let keyboard = data.init(id, ());
                keyboard.keymap(
                    KeymapFormat::XkbV1,
                    state.keys.file.as_fd(),
                    state.keys.size,
                );
                if keyboard.version() >= 4 {
                    keyboard.repeat_info(REPEAT_RATE, REPEAT_DELAY);
                }
                state.keyboards.push(keyboard.clone());
                state.focus(&keyboard);
            }
            wl_seat::Request::GetPointer { .. } | wl_seat::Request::GetTouch { .. } => {
                seat.post_error(
                    wl_seat::Error::MissingCapability,
                    "the seat has a keyboard only",
                );
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        keyboard: &WlKeyboard,
        request: wl_keyboard::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_keyboard::Request::Release) {
            state.keyboards.retain(|known| known != keyboard);
        }
    }
}

impl State {
    /// The window has the keyboard of this one: it is told, with the keys that are held (none),
    /// and then the modifiers, as the protocol asks after every `enter`. Without them the client
    /// keeps the modifiers it had when the keyboard left it: Ctrl and Alt of the chord that
    /// switched the terminal stayed down in the greeter (audit of 2026-12-30, S-01).
    fn focus(&mut self, keyboard: &WlKeyboard) {
        if self.keys.blurred {
            return;
        }
        let serial = self.next_serial();
        let held = self.held();
        if let Some(window) = &self.window {
            keyboard.enter(serial, &window.surface, Vec::new());
            keyboard.modifiers(serial, held.0, held.1, held.2, held.3);
        }
    }

    /// The modifiers that are depressed, latched and locked, and the layout, as xkb says.
    fn held(&self) -> (u32, u32, u32, u32) {
        let state = &self.keys.state;
        (
            state.serialize_mods(xkb::STATE_MODS_DEPRESSED),
            state.serialize_mods(xkb::STATE_MODS_LATCHED),
            state.serialize_mods(xkb::STATE_MODS_LOCKED),
            state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE),
        )
    }

    /// The keyboard leaves the window, and what was held is forgotten (see `Kiosk::blur_keyboard`).
    pub(crate) fn blur(&mut self) {
        if self.keys.blurred {
            return;
        }
        self.keys.blurred = true;
        self.keys.release_all();
        let serial = self.next_serial();
        if let Some(window) = &self.window {
            for keyboard in &self.keyboards {
                keyboard.leave(serial, &window.surface);
            }
        }
    }

    /// The keyboard enters the window again, with no key down.
    pub(crate) fn refocus(&mut self) {
        if !self.keys.blurred {
            return;
        }
        self.keys.blurred = false;
        self.focus_keyboards();
    }

    /// A window appeared: every keyboard that was asked for is on it.
    pub(crate) fn focus_keyboards(&mut self) {
        for keyboard in self.keyboards.clone() {
            self.focus(&keyboard);
        }
    }

    /// A key of the machine. It is given to the window that is shown; with none, it is dropped.
    pub(crate) fn key(&mut self, time: u32, code: u32, pressed: bool) {
        if self.window.is_none() || self.keyboards.is_empty() || self.keys.blurred {
            return;
        }
        let Some(keycode) = code.checked_add(8) else {
            return;
        };
        let direction = if pressed {
            xkb::KeyDirection::Down
        } else {
            xkb::KeyDirection::Up
        };
        let changed = self
            .keys
            .state
            .update_key(xkb::Keycode::new(keycode), direction);
        let serial = self.next_serial();
        let key_state = if pressed {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        let held = self.held();
        for keyboard in &self.keyboards {
            keyboard.key(serial, time, code, key_state);
            if changed != 0 {
                keyboard.modifiers(serial, held.0, held.1, held.2, held.3);
            }
        }
    }
}
