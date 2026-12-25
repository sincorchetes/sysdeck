//! Menus and the other popups: kept inside the screen, and given the keyboard and the pointer
//! while they are open.

use sysdeck_compositor::backend::input::InputTime;
use sysdeck_compositor::desktop::{
    PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, find_popup_root_surface,
    get_popup_toplevel_coords,
};
use sysdeck_compositor::input::pointer::Focus;
use sysdeck_compositor::utils::{SERIAL_COUNTER, Serial};
use sysdeck_compositor::wayland::shell::xdg::PopupSurface;

use crate::state::State;

impl State {
    /// Moves a popup that would fall outside the screen, as far as its positioner allows.
    // Places on one screen, in logical pixels: these sums cannot overflow.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn keep_on_screen(&self, popup: &PopupSurface) {
        let kind = PopupKind::Xdg(popup.clone());
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        let window = self.window_of(&root).and_then(|id| self.windows.get(&id));
        let id = self.window_of(&root);
        let output = id.and_then(|id| self.output_of_window(id));
        let (Some(window), Some(output)) = (window, output) else {
            return;
        };
        let (Some(screen), Some(window)) = (
            self.space.output_geometry(output),
            self.space.element_geometry(window),
        ) else {
            return;
        };
        // What the positioner is given is counted from the popup's parent.
        let mut room = screen;
        room.loc -= get_popup_toplevel_coords(&kind);
        room.loc -= window.loc;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(room);
        });
    }

    /// A popup asks for the input. Only one of the focused window gets it: another program
    /// cannot take the keyboard away by opening a menu.
    pub fn grab_for(&mut self, popup: PopupSurface, serial: Serial) {
        let kind = PopupKind::Xdg(popup.clone());
        let root = find_popup_root_surface(&kind).ok().filter(|root| {
            let window = self.window_of(root);
            !self.lock.is_locked() && window.is_some() && window == self.desktop.focused()
        });
        let Some(root) = root else {
            popup.send_popup_done();
            return;
        };
        let mut grab = match self.popups.grab_popup(root, kind, &self.seat, serial) {
            Ok(grab) => grab,
            Err(error) => {
                eprintln!("sysdeck-wm: a menu was refused: {error}");
                return;
            }
        };
        let previous = grab.previous_serial().unwrap_or(serial);
        let (Some(keyboard), Some(pointer)) = (self.seat.get_keyboard(), self.seat.get_pointer())
        else {
            return;
        };
        // Something else holds the input, a drag for one: the menu does not open over it.
        let taken = (keyboard.is_grabbed()
            && !(keyboard.has_grab(serial) || keyboard.has_grab(previous)))
            || (pointer.is_grabbed() && !(pointer.has_grab(serial) || pointer.has_grab(previous)));
        if taken {
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }
        keyboard.set_focus(self, grab.current_grab(), serial);
        keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        self.menu = Some(grab);
    }

    /// Closes the open menu, if there is one: what is shown or focused is about to change.
    pub fn close_menu(&mut self) {
        let Some(mut grab) = self.menu.take() else {
            return;
        };
        if grab.has_ended() {
            return;
        }
        grab.ungrab(PopupUngrabStrategy::All);
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.unset_grab(self);
        }
        if let Some(pointer) = self.seat.get_pointer() {
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), InputTime::now());
        }
    }
}
