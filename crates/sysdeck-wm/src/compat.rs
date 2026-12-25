//! What ordinary programs expect of a compositor: the selection pasted with the middle button,
//! a dialog of one program over a window of another (`xdg-foreign`), a few ways of drawing, and
//! bringing a window forward (`xdg-activation`).

use std::time::Duration;

use sysdeck_compositor::input::Seat;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{DisplayHandle, Resource};
use sysdeck_compositor::utils::Serial;
use sysdeck_compositor::wayland::alpha_modifier::AlphaModifierState;
use sysdeck_compositor::wayland::content_type::ContentTypeState;
use sysdeck_compositor::wayland::pointer_gestures::PointerGesturesState;
use sysdeck_compositor::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState,
};
use sysdeck_compositor::wayland::shell::xdg::ToplevelSurface;
use sysdeck_compositor::wayland::shell::xdg::dialog::{
    ToplevelDialogHint, XdgDialogHandler, XdgDialogState,
};
use sysdeck_compositor::wayland::single_pixel_buffer::SinglePixelBufferState;
use sysdeck_compositor::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};
use sysdeck_compositor::wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState};

use crate::client::ClientState;
use crate::color_management::ColorManagement;
use crate::state::State;
use crate::typing::Typing;

/// How long a program has to use what lets it come forward.
const TOKEN_LIFE: Duration = Duration::from_secs(10);
/// The most that can be waiting to be used.
const MOST_TOKENS: usize = 64;

pub struct Compat {
    primary: PrimarySelectionState,
    activation: XdgActivationState,
    foreign: XdgForeignState,
    // Held so their globals stay announced.
    _dialog: XdgDialogState,
    _typing: Typing,
    _single_pixel: SinglePixelBufferState,
    _alpha: AlphaModifierState,
    _content: ContentTypeState,
    _gestures: PointerGesturesState,
    pub color: ColorManagement,
    /// Headsets that programs may be given, once there is a card to say which.
    pub leases: Option<crate::lease::Leases>,
}

impl Compat {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            primary: PrimarySelectionState::new::<State>(display),
            activation: XdgActivationState::new::<State>(display),
            foreign: XdgForeignState::new::<State>(display),
            _dialog: XdgDialogState::new::<State>(display),
            _typing: Typing::new(display),
            _single_pixel: SinglePixelBufferState::new::<State>(display),
            _alpha: AlphaModifierState::new::<State>(display),
            _content: ContentTypeState::new::<State>(display),
            _gestures: PointerGesturesState::new::<State>(display),
            color: ColorManagement::new(display),
            leases: None,
        }
    }

    /// The selection of the middle button, which clipboard managers read too.
    pub fn selected(&self) -> &PrimarySelectionState {
        &self.primary
    }
}

/// A program says that a window is a dialog (and if it is modal): it floats, as one with a
/// parent does. Before the window has drawn this is seen at its first draw; after, now.
impl XdgDialogHandler for State {
    fn dialog_hint_changed(&mut self, toplevel: ToplevelSurface, _hint: ToplevelDialogHint) {
        let Some(id) = self.window_of(toplevel.wl_surface()) else {
            return;
        };
        if !self.unseen.contains(&id) {
            self.float_if_dialog(id, &toplevel, true);
        }
    }
}

impl PrimarySelectionHandler for State {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.compat.primary
    }
}

impl XdgForeignHandler for State {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.compat.foreign
    }
}

impl State {
    /// Whether the program that asks is the one the user is using, and asks because of
    /// something they did there: only then may it hand the focus on. Our notifications may
    /// too, for the program of the one that was clicked, though they never have the keyboard.
    fn may_hand_on_the_focus(&self, data: &XdgActivationTokenData) -> bool {
        if self.lock.is_locked() {
            return false;
        }
        if self.is_notifier(data) {
            return true;
        }
        let Some((serial, seat)) = &data.serial else {
            return false;
        };
        let Some(keyboard) = self.seat.get_keyboard() else {
            return false;
        };
        let focused = keyboard.current_focus();
        let focused = focused.and_then(|surface| self.display.get_client(surface.id()).ok());
        Seat::<Self>::from_resource(seat).as_ref() == Some(&self.seat)
            && focused.is_some_and(|client| data.client_id == Some(client.id()))
            && since_it_had_the_keyboard(*serial, keyboard.last_enter())
    }
}

impl State {
    /// Known by the connection we gave it, which nothing else can have.
    fn is_notifier(&self, data: &XdgActivationTokenData) -> bool {
        let client = data.client_id.clone();
        let known = client.and_then(|id| self.display.backend_handle().get_client_data(id).ok());
        known.is_some_and(|data| {
            let state = data.downcast_ref::<ClientState>();
            state.is_some_and(ClientState::is_notifier)
        })
    }
}

fn since_it_had_the_keyboard(serial: Serial, entered: Option<Serial>) -> bool {
    entered.is_some_and(|entered| serial.is_no_older_than(&entered))
}

impl XdgActivationHandler for State {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.compat.activation
    }

    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let mut waiting = 0_usize;
        self.compat.activation.retain_tokens(|_, kept| {
            let fresh = kept.timestamp.elapsed() < TOKEN_LIFE;
            waiting = waiting.saturating_add(usize::from(fresh));
            fresh
        });
        waiting <= MOST_TOKENS && self.may_hand_on_the_focus(&data)
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        // Once each.
        self.compat.activation.remove_token(&token);
        if data.timestamp.elapsed() >= TOKEN_LIFE || self.lock.is_locked() {
            return;
        }
        if let Some(window) = self.window_of(&surface)
            && self.desktop.focus_window(window)
        {
            self.arrange();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_happened_since_the_program_had_the_keyboard_counts() {
        let entered = Some(Serial::from(10));
        assert!(since_it_had_the_keyboard(Serial::from(10), entered));
        assert!(since_it_had_the_keyboard(Serial::from(11), entered));
        assert!(!since_it_had_the_keyboard(Serial::from(9), entered));
        assert!(!since_it_had_the_keyboard(Serial::from(11), None));
    }
}
