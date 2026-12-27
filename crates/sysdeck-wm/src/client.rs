//! What each client may ask for: the programs of the session are the ones we start ourselves.

use std::sync::atomic::{AtomicBool, Ordering};

use sysdeck_compositor::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason,
};
use sysdeck_compositor::wayland::compositor::CompositorClientState;

use crate::budget::Budget;

/// The namespace of the layer of the menu of the bar (`sysdeck-bar`, `screen/popup.rs`): the only one of
/// the bar that may keep the keyboard, and only while it is open.
pub const BAR_MENU: &str = "sysdeck-bar-menu";

/// What is kept for each client.
#[derive(Default)]
pub struct ClientState {
    pub compositor: CompositorClientState,
    /// What it holds at once, and may not hold more of (`budget.rs`).
    pub budget: Budget,
    gone: AtomicBool,
    role: Role,
}

/// What a client may ask for. The session ones are the programs we start ourselves.
#[derive(Default, PartialEq, Eq)]
enum Role {
    #[default]
    Application,
    Locker,
    Bar,
    Notifier,
    Agent,
    Shot,
    Portal,
    Recorder,
    InputMethod,
    /// A program that connected through the socket a sandbox made (`wp-security-context`).
    Sandboxed,
}

impl ClientState {
    /// The program started to lock the screen.
    pub fn locker() -> Self {
        Self {
            role: Role::Locker,
            ..Self::default()
        }
    }

    /// The program started to be the bar.
    pub fn bar() -> Self {
        Self {
            role: Role::Bar,
            ..Self::default()
        }
    }

    /// The program started to show notifications.
    pub fn notifier() -> Self {
        Self {
            role: Role::Notifier,
            ..Self::default()
        }
    }

    /// Whether it may draw over the windows (`layer-shell`).
    pub fn may_draw_over(&self) -> bool {
        matches!(
            self.role,
            Role::Bar | Role::Notifier | Role::Agent | Role::Shot | Role::Portal
        )
    }

    /// A program of a sandbox: it has the rights of any program, less the ones that act on the
    /// others (the clipboard of every program, making a context of its own).
    pub fn sandboxed() -> Self {
        Self {
            role: Role::Sandboxed,
            ..Self::default()
        }
    }

    pub fn is_sandboxed(&self) -> bool {
        self.role == Role::Sandboxed
    }

    /// The program that is handed a screenshot.
    pub fn shot() -> Self {
        Self {
            role: Role::Shot,
            ..Self::default()
        }
    }

    /// The program that asks the user before the screen is shared.
    pub fn portal() -> Self {
        Self {
            role: Role::Portal,
            ..Self::default()
        }
    }

    /// The program that records the screen, started by the key of recording.
    pub fn recorder() -> Self {
        Self {
            role: Role::Recorder,
            ..Self::default()
        }
    }

    /// The program that turns keys into text for the user (fcitx5, ibus), named by
    /// `SYSDECK_WM_INPUT_METHOD`.
    pub fn input_method() -> Self {
        Self {
            role: Role::InputMethod,
            ..Self::default()
        }
    }

    /// Whether it may type for the user (`input-method`, `virtual-keyboard`): only the input
    /// method of the session.
    pub fn may_type_for_the_user(&self) -> bool {
        self.role == Role::InputMethod
    }

    /// Whether it may see the screen (`ext-image-copy-capture`): the portal, which asks, and the
    /// recorder, which the user started with a key of its own.
    pub fn may_see_the_screen(&self) -> bool {
        matches!(self.role, Role::Portal | Role::Recorder)
    }

    /// The program that asks for passwords.
    pub fn agent() -> Self {
        Self {
            role: Role::Agent,
            ..Self::default()
        }
    }

    /// Whether a surface of it may keep the keyboard to itself: to ask for a password, or what to
    /// share, so that nothing else can take the keys.
    pub fn may_take_the_keyboard(&self) -> bool {
        matches!(self.role, Role::Agent | Role::Shot | Role::Portal)
    }

    /// Whether its layer called `namespace` is the **menu** of the bar, which may keep the keyboard
    /// while it is open (the arrows, Enter and Escape). The strip of the bar never takes it, and a
    /// program that is not the bar gets nothing by giving its layer that name.
    pub fn may_take_the_keyboard_for_a_menu(&self, namespace: &str) -> bool {
        self.role == Role::Bar && namespace == BAR_MENU
    }

    pub fn may_lock(&self) -> bool {
        self.role == Role::Locker
    }

    pub fn is_notifier(&self) -> bool {
        self.role == Role::Notifier
    }

    pub fn is_bar(&self) -> bool {
        self.role == Role::Bar
    }

    /// Whether it is a program of the session, which the compositor started itself.
    pub fn is_session(&self) -> bool {
        !matches!(self.role, Role::Application | Role::Sandboxed)
    }

    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }
}

impl ClientData for ClientState {
    fn initialized(&self, _client: ClientId) {}
    fn disconnected(&self, _client: ClientId, reason: DisconnectReason) {
        // A program that leaves on its own is normal; one that is cut off says why.
        if let DisconnectReason::ProtocolError(error) = reason {
            eprintln!(
                "sysdeck-wm: a program was disconnected: {} (object {}, code {})",
                error.message, error.object_interface, error.code
            );
        }
        self.gone.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::ClientState;

    #[test]
    fn only_the_portal_and_the_recorder_see_the_screen() {
        assert!(ClientState::portal().may_see_the_screen());
        assert!(ClientState::recorder().may_see_the_screen());
        for other in [
            ClientState::default(),
            ClientState::locker(),
            ClientState::bar(),
            ClientState::notifier(),
            ClientState::agent(),
            ClientState::shot(),
        ] {
            assert!(!other.may_see_the_screen());
        }
    }

    #[test]
    fn the_portal_has_a_window_to_ask_in_and_nothing_more() {
        let portal = ClientState::portal();
        // Its window to choose is over the others and has the keyboard, like the password one.
        assert!(portal.may_draw_over());
        assert!(portal.may_take_the_keyboard());
        assert!(!portal.may_lock());
        assert!(!portal.is_bar());
        assert!(!portal.is_notifier());
    }

    #[test]
    fn the_others_that_draw_over_cannot_see_the_screen() {
        for other in [
            ClientState::bar(),
            ClientState::agent(),
            ClientState::notifier(),
        ] {
            assert!(other.may_draw_over());
            assert!(!other.may_see_the_screen());
        }
    }

    #[test]
    fn an_ordinary_program_may_do_none_of_what_the_session_ones_may() {
        let program = ClientState::default();
        assert!(!program.may_draw_over());
        assert!(!program.may_take_the_keyboard());
        assert!(!program.may_lock());
        assert!(!program.may_see_the_screen());
        assert!(!program.is_bar());
        assert!(!program.is_notifier());
        assert!(!program.is_gone());
    }

    #[test]
    fn each_program_of_the_session_may_do_what_it_is_for() {
        // The bar and the notifications draw over the windows and do not take the keyboard to ask for
        // anything: only the menu of the bar does, while it is open (below).
        for shown in [ClientState::bar(), ClientState::notifier()] {
            assert!(shown.may_draw_over());
            assert!(!shown.may_take_the_keyboard());
            assert!(!shown.may_lock());
        }
        assert!(ClientState::bar().is_bar() && !ClientState::bar().is_notifier());
        assert!(ClientState::notifier().is_notifier() && !ClientState::notifier().is_bar());
        // The ones that ask the user something take the keyboard to themselves.
        for asking in [ClientState::agent(), ClientState::shot()] {
            assert!(asking.may_draw_over());
            assert!(asking.may_take_the_keyboard());
            assert!(!asking.may_lock());
            assert!(!asking.is_bar() && !asking.is_notifier());
        }
        // Only the locker locks, and it neither draws over nor takes the keys of a window.
        let locker = ClientState::locker();
        assert!(locker.may_lock());
        assert!(!locker.may_draw_over() && !locker.may_take_the_keyboard());
    }

    #[test]
    fn the_recorder_sees_the_screen_and_draws_nothing() {
        let recorder = ClientState::recorder();
        assert!(recorder.may_see_the_screen());
        assert!(!recorder.may_draw_over());
        assert!(!recorder.may_take_the_keyboard());
        assert!(!recorder.may_lock());
    }

    #[test]
    fn a_program_of_a_sandbox_is_known_and_may_do_none_of_what_the_session_does() {
        let sandboxed = ClientState::sandboxed();
        assert!(sandboxed.is_sandboxed());
        assert!(!ClientState::default().is_sandboxed());
        assert!(!ClientState::portal().is_sandboxed());
        assert!(!sandboxed.may_draw_over());
        assert!(!sandboxed.may_take_the_keyboard());
        assert!(!sandboxed.may_see_the_screen());
        assert!(!sandboxed.may_lock());
        assert!(!sandboxed.may_type_for_the_user());
        assert!(!sandboxed.is_bar() && !sandboxed.is_notifier());
    }
}

#[cfg(test)]
mod menu_tests;

mod claim;
pub use claim::{Claim, holder};
