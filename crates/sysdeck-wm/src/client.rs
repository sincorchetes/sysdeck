//! What each client may ask for: the programs of the session are the ones we start ourselves.

use std::sync::atomic::{AtomicBool, Ordering};

use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::wayland::compositor::CompositorClientState;

/// What is kept for each client.
#[derive(Default)]
pub struct ClientState {
    pub compositor: CompositorClientState,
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
            Role::Bar | Role::Notifier | Role::Agent | Role::Shot
        )
    }

    /// The program that is handed a screenshot.
    pub fn shot() -> Self {
        Self {
            role: Role::Shot,
            ..Self::default()
        }
    }

    /// The program that asks for passwords.
    pub fn agent() -> Self {
        Self {
            role: Role::Agent,
            ..Self::default()
        }
    }

    /// Whether a surface of it may keep the keyboard to itself: only to ask for a password,
    /// so that nothing else can take the keys.
    pub fn may_take_the_keyboard(&self) -> bool {
        matches!(self.role, Role::Agent | Role::Shot)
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
