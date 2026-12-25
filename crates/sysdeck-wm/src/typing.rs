//! Writing in other languages: `text-input` lets a program say where the user is writing, to the
//! program that has the keyboard and nobody else; `input-method` and `virtual-keyboard` are what
//! an input method (fcitx5, ibus) needs to turn keys into text and to give back the ones it does
//! not use. **Those two type for the user, so only the program that `SYSDECK_WM_INPUT_METHOD`
//! names is given them**, with a connection of its own, as the other programs of the session.
//! Unset, nothing is started and no program can type for another.
//!
//! The window of candidates of the input method is a popup of the window that has the keyboard,
//! drawn with its menus.

use std::env;

use sysdeck_compositor::backend::input::{Event, InputEvent, KeyboardKeyEvent};
use sysdeck_compositor::desktop::PopupKind;
use sysdeck_compositor::input::keyboard::FilterResult;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle};
use sysdeck_compositor::utils::{Logical, Rectangle, SERIAL_COUNTER};
use sysdeck_compositor::wayland::input_method::{
    InputMethodHandler, InputMethodManagerState, PopupSurface,
};
use sysdeck_compositor::wayland::text_input::{TextInputActivation, TextInputManagerState};
use sysdeck_compositor::wayland::virtual_keyboard::{
    VirtualKeyboardBackend, VirtualKeyboardHandler, VirtualKeyboardManagerState,
    VirtualKeyboardSpecialEvent,
};

use crate::client::ClientState;
use crate::state::State;

/// The environment variable that names the input method.
const PROGRAM: &str = "SYSDECK_WM_INPUT_METHOD";

/// Held so the globals stay announced.
pub struct Typing {
    _text: TextInputManagerState,
    _method: InputMethodManagerState,
    _keyboard: VirtualKeyboardManagerState,
}

impl Typing {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            _text: TextInputManagerState::new::<State>(display),
            _method: InputMethodManagerState::new::<State, _>(display, may_type),
            _keyboard: VirtualKeyboardManagerState::new::<State, _>(display, may_type),
        }
    }
}

/// Whether a program is the input method of the session.
fn may_type(client: &Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_some_and(ClientState::may_type_for_the_user)
}

impl State {
    /// Starts the input method named by `SYSDECK_WM_INPUT_METHOD`, if one is.
    pub fn start_input_method(&mut self) {
        let Some(program) = env::var_os(PROGRAM).filter(|name| !name.is_empty()) else {
            return;
        };
        if let Err(error) = self.start_session_program(&program, &[], ClientState::input_method()) {
            eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            );
        }
    }
}

impl TextInputActivation for State {}

impl InputMethodHandler for State {
    fn new_popup(&mut self, surface: PopupSurface) {
        if let Err(error) = self.popups.track_popup(PopupKind::from(surface)) {
            eprintln!("sysdeck-wm: a window of the input method was refused: {error}");
        }
        self.needs_redraw = true;
    }

    fn popup_repositioned(&mut self, _surface: PopupSurface) {
        self.needs_redraw = true;
    }

    fn dismiss_popup(&mut self, surface: PopupSurface) {
        if let Some(parent) = surface.get_parent().map(|parent| parent.surface.clone()) {
            let _ = sysdeck_compositor::desktop::PopupManager::dismiss_popup(
                &parent,
                &PopupKind::from(surface),
            );
        }
        self.needs_redraw = true;
    }

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.windows
            .values()
            .find(|window| {
                window
                    .toplevel()
                    .is_some_and(|top| top.wl_surface() == parent)
            })
            .map(|window| window.geometry())
            .unwrap_or_default()
    }
}

impl VirtualKeyboardHandler for State {
    /// What the input method sends: the keys it did not use and the modifiers. They are not
    /// shortcuts: they were typed already, so they go to the program as they are.
    fn process_virtual_keyboard_event(&mut self, event: InputEvent<VirtualKeyboardBackend>) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        match event {
            // Its keys mean something only with its own keymap, which is then the seat's.
            InputEvent::DeviceAdded { device }
            | InputEvent::Special(VirtualKeyboardSpecialEvent::KeymapChanged { device }) => {
                if let Some(keymap) = device.keymap()
                    && let Err(error) = keyboard.set_keymap_from_keymap_file(self, keymap)
                {
                    eprintln!("sysdeck-wm: the keymap of the input method was refused: {error}");
                }
            }
            InputEvent::Keyboard { event } => {
                let source = event.device().source();
                keyboard.input_from_source(
                    source,
                    self,
                    event.key_code(),
                    event.state(),
                    SERIAL_COUNTER.next_serial(),
                    event.time(),
                    |_, _, _| FilterResult::<()>::Forward,
                );
            }
            InputEvent::Special(VirtualKeyboardSpecialEvent::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            }) => {
                keyboard.with_xkb_state(self, |mut context| {
                    context.set_modifier_mask(mods_depressed, mods_latched, mods_locked, group);
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
