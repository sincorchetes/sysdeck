//! What is drawn over the windows (`layer-shell`): the bar and the notifications, programs of
//! the session started with a connection of their own, the only ones offered it. What one keeps
//! for itself at an edge of the screen is not given to windows. A window that fills the screen
//! covers them, all but those of the overlay.

use std::env;
use std::ffi::OsString;
use std::time::Duration;

use sysdeck_compositor::desktop::{LayerSurface, WindowSurfaceType, layer_map_for_output};
use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_output::WlOutput;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle, Resource};
use sysdeck_compositor::utils::{Clock, IsAlive, Logical, Monotonic, Point};
use sysdeck_compositor::wayland::shell::wlr_layer::{
    self, KeyboardInteractivity, Layer, WlrLayerShellHandler, WlrLayerShellState,
};
use sysdeck_wm_tree::Rect;

use crate::client::{Claim, ClientState, holder};
use crate::monitors::id_of;
use crate::scaling::tell_scale;
use crate::state::State;

const BAR: &str = "sysdeck-bar";
const NOTIFIER: &str = "sysdeck-notifyd";
const AGENT: &str = "sysdeck-polkit";
/// A bar has one surface and the notifications two; this leaves room without leaving it open.
const MOST_SURFACES: usize = 8;

pub fn layer_shell(display: &DisplayHandle) -> WlrLayerShellState {
    WlrLayerShellState::new_with_filter::<State, _>(display, |client| {
        client
            .get_data::<ClientState>()
            .is_some_and(ClientState::may_draw_over)
    })
}

/// Whether a client is the bar: only it is told of the workspaces.
pub fn is_bar(client: &Client) -> bool {
    client
        .get_data::<ClientState>()
        .is_some_and(ClientState::is_bar)
}

impl State {
    /// Starts `sysdeck-bar`, or what `SYSDECK_WM_BAR` names; an empty name is no bar.
    pub fn start_bar(&mut self) {
        self.start_drawer("SYSDECK_WM_BAR", BAR, ClientState::bar());
    }

    /// Starts `sysdeck-notifyd`, or what `SYSDECK_WM_NOTIFIER` names.
    pub fn start_notifier(&mut self) {
        self.start_drawer("SYSDECK_WM_NOTIFIER", NOTIFIER, ClientState::notifier());
    }

    /// Starts `sysdeck-polkit`, or what `SYSDECK_WM_AGENT` names. Only on the bare screen:
    /// nested, the session of logind is the host's, with its own agent.
    pub fn start_agent(&mut self) {
        if self.bare {
            self.start_drawer("SYSDECK_WM_AGENT", AGENT, ClientState::agent());
        }
    }

    /// The window that has the keyboard to itself while it is there: the one that is asking for a
    /// password, or else the menu of the bar. **What asks for a password goes first**, whichever
    /// opened first: a menu that opens later does not take the keys from it. Behind the lock none
    /// takes them (`give_focus`).
    pub fn exclusive_surface(&self) -> Option<WlSurface> {
        let mut asking = Vec::new();
        for output in self.space.outputs() {
            let map = layer_map_for_output(output);
            for layer in map.layers() {
                if layer.cached_state().keyboard_interactivity != KeyboardInteractivity::Exclusive {
                    continue;
                }
                let claim = layer
                    .wl_surface()
                    .client()
                    .map_or(Claim::Refused, |client| {
                        let state = client.get_data::<ClientState>();
                        state.map_or(Claim::Refused, |state| state.claim_for(layer.namespace()))
                    });
                asking.push((claim, layer.wl_surface().clone()));
            }
        }
        holder(asking)
    }

    fn start_drawer(&mut self, variable: &str, usual: &str, client: ClientState) {
        let program = env::var_os(variable).unwrap_or_else(|| OsString::from(usual));
        if program.is_empty() {
            return;
        }
        if let Err(error) = self.start_session_program(&program, &[], client) {
            eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            );
        }
    }

    /// The part of the screen with the keyboard left for windows.
    pub fn work_area(&self) -> Option<Rect> {
        self.work_area_of(self.current_output()?)
    }

    /// The part of a screen left for windows.
    pub fn work_area_of(&self, output: &Output) -> Option<Rect> {
        let screen = self.area_of(output)?;
        let map = layer_map_for_output(output);
        if map.layers().next().is_none() {
            return Some(screen);
        }
        let free = map.non_exclusive_zone();
        Some(Rect {
            x: screen.x.saturating_add(free.loc.x),
            y: screen.y.saturating_add(free.loc.y),
            width: u32::try_from(free.size.w).ok()?,
            height: u32::try_from(free.size.h).ok()?,
        })
    }

    /// The surfaces drawn over the windows of a screen and where each starts, the front one
    /// first.
    pub fn layer_surfaces(&self, output: &Output) -> Vec<(WlSurface, Point<i32, Logical>)> {
        let (Some(id), Some(screen)) = (id_of(output), self.area_of(output)) else {
            return Vec::new();
        };
        // A window that fills the screen is over all but the overlay: neither seen nor clicked.
        let covered = self.desktop.fullscreen_on(id).is_some();
        let map = layer_map_for_output(output);
        // The overlay first; among equals the newest, which `rev` gives.
        let overlay = |layer: &&LayerSurface| layer.layer() == Layer::Overlay;
        let front = map.layers().rev().filter(overlay);
        let rest = map.layers().rev().filter(|l| !overlay(l) && !covered);
        front
            .chain(rest)
            .filter_map(|layer| {
                let (placed, own) = (map.layer_geometry(layer)?.loc, layer.geometry().loc);
                let at = Point::from((
                    screen.x.saturating_add(placed.x).saturating_sub(own.x),
                    screen.y.saturating_add(placed.y).saturating_sub(own.y),
                ));
                Some((layer.wl_surface().clone(), at))
            })
            .collect()
    }

    pub fn send_layer_frames(&self, output: &Output) {
        let elapsed = Duration::from(Clock::<Monotonic>::new().now());
        for layer in layer_map_for_output(output).layers() {
            layer.with_surfaces(|_, states| tell_scale(states, output));
            layer.send_frame(output, elapsed, None, |_, _| Some(output.clone()));
        }
    }

    /// The screen a surface drawn over the windows is on.
    fn output_of_layer(&self, surface: &WlSurface) -> Option<Output> {
        let on = |output: &&Output| {
            let map = layer_map_for_output(output);
            map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .is_some()
        };
        self.space.outputs().find(on).cloned()
    }

    /// Run on every commit: a surface of the bar may ask for another size or place.
    pub fn committed_layer(&mut self, surface: &WlSurface) {
        let Some(output) = self.output_of_layer(surface) else {
            return;
        };
        let before = self.work_area_of(&output);
        {
            let mut map = layer_map_for_output(&output);
            let found = map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL);
            let Some(layer) = found.cloned() else {
                return;
            };
            map.arrange();
            // The first one answers the first commit; later ones go only if something changed.
            layer.layer_surface().send_pending_configure();
        }
        if self.work_area_of(&output) != before {
            self.arrange();
        }
        // A window that asks for a password takes the keyboard as soon as it says so.
        if self.exclusive_surface().as_ref() == Some(surface) {
            self.close_menu();
            self.give_focus();
        }
    }
}

impl WlrLayerShellHandler for State {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell
    }

    /// On the screen asked for, or else on the one with the keyboard.
    fn new_layer_surface(
        &mut self,
        surface: wlr_layer::LayerSurface,
        output: Option<WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        let asked = output.as_ref().and_then(Output::from_resource);
        let asked = asked.filter(|asked| id_of(asked).is_some());
        let Some(output) = asked.or_else(|| self.current_output().cloned()) else {
            surface.send_close();
            return;
        };
        let mut map = layer_map_for_output(&output);
        if map.layers().count() >= MOST_SURFACES {
            surface.send_close();
            return;
        }
        if let Err(error) = map.map_layer(&LayerSurface::new(surface, namespace)) {
            eprintln!("sysdeck-wm: a surface of the bar was refused: {error}");
        }
    }

    fn layer_destroyed(&mut self, surface: wlr_layer::LayerSurface) {
        // A screen that was unplugged took its surfaces with it: nothing left to unmap.
        if let Some(output) = self.output_of_layer(surface.wl_surface()) {
            let before = self.work_area_of(&output);
            {
                let mut map = layer_map_for_output(&output);
                let found = map.layers().find(|l| *l.layer_surface() == surface);
                if let Some(layer) = found.cloned() {
                    map.unmap_layer(&layer);
                }
            }
            // A notification that goes must not close an open menu, as arranging would.
            if self.work_area_of(&output) != before {
                self.arrange();
            }
        }
        // The keyboard goes back to the window that had it, if this one had taken it. Asked of
        // the keyboard and not of the program, which may be gone already.
        let held = self.seat.get_keyboard().and_then(|k| k.current_focus());
        if held.is_none_or(|held| held == *surface.wl_surface() || !held.alive()) {
            self.give_focus();
        }
        self.needs_redraw = true;
    }
}
