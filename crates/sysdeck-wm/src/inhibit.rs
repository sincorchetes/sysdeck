//! `keyboard-shortcuts-inhibit`: a virtual machine, a remote desktop or a game asks for every
//! key, with no shortcut of ours taken. It is given **only while its window has the keyboard
//! and fills its screen**, and one key is never given: the main modifier with Escape takes the
//! keys back from the window that has them, until it asks again (a new inhibitor). The keys of
//! the laptop (volume, light) and the change of console still work.
//!
//! Asking the user, program by program, as the plan was, is a window of its own and is to come.

use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::wayland::keyboard_shortcuts_inhibit::{
    KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor,
    KeyboardShortcutsInhibitorSeat,
};

use crate::state::State;

pub struct Inhibit {
    state: KeyboardShortcutsInhibitState,
    inhibitors: Vec<KeyboardShortcutsInhibitor>,
    /// The surfaces whose keys the user took back.
    taken_back: Vec<WlSurface>,
}

/// The most inhibitors kept: a program that asks for more is not heard.
const MOST_INHIBITORS: usize = 64;

impl Inhibit {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            state: KeyboardShortcutsInhibitState::new::<State>(display),
            inhibitors: Vec::new(),
            taken_back: Vec::new(),
        }
    }
}

/// Whether a window has the keys: it has the keyboard, it fills its screen and the user has
/// not taken them back.
fn granted(focused: bool, filling: bool, taken_back: bool) -> bool {
    focused && filling && !taken_back
}

impl KeyboardShortcutsInhibitHandler for State {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.inhibit.state
    }

    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        if self.inhibit.inhibitors.len() < MOST_INHIBITORS {
            self.inhibit
                .taken_back
                .retain(|s| s != inhibitor.wl_surface());
            self.inhibit.inhibitors.push(inhibitor);
            self.refresh_inhibitors();
        }
    }

    fn inhibitor_destroyed(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        self.inhibit.inhibitors.retain(|kept| *kept != inhibitor);
        self.inhibit
            .taken_back
            .retain(|surface| surface != inhibitor.wl_surface());
    }
}

impl State {
    /// The surface of the window that fills the screen with the keyboard, if one does.
    fn filling_surface(&self) -> Option<WlSurface> {
        let id = self.desktop.fullscreen()?;
        let window = self.windows.get(&id)?;
        Some(window.toplevel()?.wl_surface().clone())
    }

    /// Whether the window that has the keyboard has the keys now.
    pub fn shortcuts_inhibited(&self) -> bool {
        let focus = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus());
        focus.is_some_and(|surface| {
            self.seat
                .keyboard_shortcuts_inhibitor_for_surface(&surface)
                .is_some_and(|inhibitor| inhibitor.is_active())
        })
    }

    /// Tells each program whether it has the keys, after the focus or what fills the screen
    /// changed.
    pub fn refresh_inhibitors(&mut self) {
        let focus = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus());
        let filling = self.filling_surface();
        for inhibitor in &self.inhibit.inhibitors {
            let surface = inhibitor.wl_surface();
            let given = granted(
                focus.as_ref() == Some(surface),
                filling.as_ref() == Some(surface),
                self.inhibit.taken_back.contains(surface),
            );
            match (given, inhibitor.is_active()) {
                (true, false) => inhibitor.activate(),
                (false, true) => inhibitor.inactivate(),
                _ => {}
            }
        }
    }

    /// The fixed key: the window that has the keys gives them back.
    pub fn take_keys_back(&mut self) {
        let focus = self
            .seat
            .get_keyboard()
            .and_then(|keyboard| keyboard.current_focus());
        if let Some(surface) = focus
            && !self.inhibit.taken_back.contains(&surface)
        {
            eprintln!(
                "sysdeck-wm: the shortcuts were taken back from a program that had every key"
            );
            self.inhibit.taken_back.push(surface);
        }
        self.refresh_inhibitors();
    }
}

#[cfg(test)]
mod tests;
