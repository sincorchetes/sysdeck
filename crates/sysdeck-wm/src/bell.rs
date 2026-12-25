//! `xdg-system-bell`: a program rings the bell (a terminal does, on `BEL`). There is no sound
//! in the compositor, so the border of the window flashes in the color of warnings for a moment.

use std::time::{Duration, Instant};

use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::wayland::xdg_system_bell::{XdgSystemBellHandler, XdgSystemBellState};
use sysdeck_wm_tree::WindowId;

use crate::app::App;
use crate::state::State;

/// How long the border is told apart.
const FLASH: Duration = Duration::from_millis(300);

pub struct Bell {
    // Held so the global stays announced.
    _state: XdgSystemBellState,
    events: LoopHandle<'static, App>,
    rung: Option<(WindowId, Instant)>,
}

impl Bell {
    pub fn new(display: &DisplayHandle, events: LoopHandle<'static, App>) -> Self {
        Self {
            _state: XdgSystemBellState::new::<State>(display),
            events,
            rung: None,
        }
    }

    /// Whether the border of a window is flashing.
    pub fn is_ringing(&self, window: WindowId) -> bool {
        ringing(self.rung, window, Instant::now())
    }
}

/// Whether `window` is the one that rang and `FLASH` has not gone by since.
fn ringing(rung: Option<(WindowId, Instant)>, window: WindowId, now: Instant) -> bool {
    rung.is_some_and(|(who, at)| who == window && now.saturating_duration_since(at) < FLASH)
}

impl XdgSystemBellHandler for State {
    /// A bell of a surface is the window's; one of no surface, the one with the keyboard's.
    fn ring(&mut self, surface: Option<WlSurface>) {
        let window = surface
            .and_then(|surface| self.window_of(&surface))
            .or_else(|| self.desktop.focused());
        let Some(window) = window else {
            return;
        };
        self.bell.rung = Some((window, Instant::now()));
        self.needs_redraw = true;
        // The border goes back when the time is up, and nothing else would draw it again.
        let again = Timer::from_duration(FLASH);
        let _ = self.bell.events.insert_source(again, |_, _, app| {
            app.state.needs_redraw = true;
            TimeoutAction::Drop
        });
    }
}

#[cfg(test)]
mod tests;
