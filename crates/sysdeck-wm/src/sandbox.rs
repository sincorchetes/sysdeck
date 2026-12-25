//! `wp-security-context`: a sandbox (Flatpak, for one) makes a socket of its own for the program
//! it runs, and what connects to it is a program of the sandbox: it is given none of the
//! protocols that act on the others, and it cannot make a context of its own. The ones that
//! `sysdeck_compositor` lets the compositor choose for are the clipboard of every program (`data-control`)
//! and this one; the rest are as for any program, and say so in `docs/design/compositor-protocols.md`.

use std::sync::Arc;

use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle};
use sysdeck_compositor::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource, SecurityContextState,
};

use crate::app::App;
use crate::client::ClientState;
use crate::state::State;

pub struct Sandbox {
    // Held so the global stays announced.
    _state: SecurityContextState,
    events: LoopHandle<'static, App>,
}

impl Sandbox {
    pub fn new(display: &DisplayHandle, events: LoopHandle<'static, App>) -> Self {
        Self {
            _state: SecurityContextState::new::<State, _>(display, trusted),
            events,
        }
    }
}

/// Whether a program is not one of a sandbox. It must be so for the clients that see the
/// global, or a sandbox could make another with more rights than its own.
pub fn trusted(client: &Client) -> bool {
    !client
        .get_data::<ClientState>()
        .is_some_and(ClientState::is_sandboxed)
}

impl SecurityContextHandler for State {
    fn context_created(
        &mut self,
        source: SecurityContextListenerSource,
        _context: SecurityContext,
    ) {
        let listening = self.sandbox.events.insert_source(source, |stream, _, app| {
            let client = Arc::new(ClientState::sandboxed());
            if let Err(error) = app.display.handle().insert_client(stream, client) {
                eprintln!("sysdeck-wm: a program of a sandbox could not connect: {error}");
            }
        });
        if let Err(error) = listening {
            eprintln!("sysdeck-wm: the socket of a sandbox is not listened to: {error}");
        }
    }
}
