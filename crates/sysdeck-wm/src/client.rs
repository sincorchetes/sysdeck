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
    Confirm,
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
            Role::Bar
                | Role::Notifier
                | Role::Agent
                | Role::Shot
                | Role::Portal
                | Role::Confirm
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

    /// The program that asks the user before a recording that was asked for by file starts
    /// (`record/confirm.rs`): it has a box to ask in, with the keyboard, and nothing else.
    pub fn confirm() -> Self {
        Self {
            role: Role::Confirm,
            ..Self::default()
        }
    }

    /// Whether a surface of it may keep the keyboard to itself: to ask for a password, what to
    /// share or whether to record, so that nothing else can take the keys.
    pub fn may_take_the_keyboard(&self) -> bool {
        matches!(
            self.role,
            Role::Agent | Role::Shot | Role::Portal | Role::Confirm
        )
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
mod tests;

#[cfg(test)]
mod menu_tests;

mod claim;
pub use claim::{Claim, holder};
