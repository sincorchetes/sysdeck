//! Tearing, for the games that ask for it: `wp-tearing-control-v1` lets a program say that a
//! surface may tear, and the page flips of a screen are then asynchronous (`sysdeck_compositor` with the
//! change of `docs/design/compositor.md`, "Tearing"). Only ever for a window that fills the
//! screen, with nothing locked: whatever else is on the screen is drawn as always.
//!
//! The programs that do not speak the protocol (X11 games, Proton) are named with
//! `SYSDECK_WM_TEARING`: application names separated by commas, a name ending in `*` stands
//! for all that begin so (`steam_app_*`), and `*` alone for any window that fills the screen.

use std::env;
use std::sync::atomic::{AtomicBool, Ordering};

use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_protocols::wp::tearing_control::v1::server::wp_tearing_control_manager_v1::{
    self, WpTearingControlManagerV1,
};
use sysdeck_compositor::reexports::wayland_protocols::wp::tearing_control::v1::server::wp_tearing_control_v1::{
    self, PresentationHint, WpTearingControlV1,
};
use sysdeck_compositor::reexports::wayland_server::backend::ClientId;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource, WEnum};
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::wayland::{Dispatch2, GlobalDispatch2};

use crate::monitors::id_of;
use crate::state::State;
use crate::toplevels::names;

/// The environment variable that names the programs allowed to tear.
const RULES: &str = "SYSDECK_WM_TEARING";

/// The most names, and the longest, that are looked at: what is beyond is not.
const MOST_RULES: usize = 64;
const LONGEST_RULE: usize = 128;

pub struct Tearing {
    rules: Vec<String>,
}

pub struct Global;
pub struct Manager;
/// The surface a control belongs to.
pub struct Control(WlSurface);

/// What a surface says of itself, kept with it.
#[derive(Default)]
struct Surface {
    /// Whether it has a control: a second is an error.
    controlled: AtomicBool,
    /// Whether the program said it may tear.
    asynchronous: AtomicBool,
}

impl Tearing {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<State, WpTearingControlManagerV1, _>(1, Global);
        Self {
            rules: rules_from(env::var(RULES).ok().as_deref()),
        }
    }
}

/// The names of `value`, bounded.
fn rules_from(value: Option<&str>) -> Vec<String> {
    value
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.len() <= LONGEST_RULE)
        .take(MOST_RULES)
        .map(str::to_owned)
        .collect()
}

/// Whether the name of a program is one of the rules.
fn matches(rule: &str, app: &str) -> bool {
    match rule.strip_suffix('*') {
        Some(prefix) => app.starts_with(prefix),
        None => rule == app,
    }
}

/// Whether a window may tear: the program said so, or it is named.
fn allowed(rules: &[String], said: bool, app: Option<&str>) -> bool {
    said || app.is_some_and(|app| rules.iter().any(|rule| matches(rule, app)))
}

fn mark(surface: &WlSurface, change: impl FnOnce(&Surface)) {
    with_states(surface, |states| {
        change(states.data_map.get_or_insert_threadsafe(Surface::default));
    });
}

fn said(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<Surface>()
            .is_some_and(|surface| surface.asynchronous.load(Ordering::SeqCst))
    })
}

impl State {
    /// Whether the page flips of `output` may be asynchronous now: a window fills it, nothing
    /// is locked, and the window may tear.
    pub fn wants_tearing(&self, output: &Output) -> bool {
        if self.lock.is_locked() {
            return false;
        }
        let window = id_of(output).and_then(|screen| self.desktop.fullscreen_on(screen));
        let top = window
            .and_then(|id| self.windows.get(&id))
            .and_then(|window| window.toplevel());
        top.is_some_and(|top| {
            let (title, app) = names(top);
            let by_rule = self.ruling.tears(&app, &title);
            by_rule || allowed(&self.tearing.rules, said(top.wl_surface()), Some(&app))
        })
    }
}

impl GlobalDispatch2<WpTearingControlManagerV1, State> for Global {
    fn bind(
        &self,
        _state: &mut State,
        _display: &DisplayHandle,
        _client: &Client,
        resource: New<WpTearingControlManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, Manager);
    }
}

impl Dispatch2<WpTearingControlManagerV1, State> for Manager {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        manager: &WpTearingControlManagerV1,
        request: wp_tearing_control_manager_v1::Request,
        _display: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        let wp_tearing_control_manager_v1::Request::GetTearingControl { id, surface } = request
        else {
            return;
        };
        let mut taken = false;
        mark(&surface, |data| {
            taken = data.controlled.swap(true, Ordering::SeqCst);
        });
        if taken {
            manager.post_error(
                wp_tearing_control_manager_v1::Error::TearingControlExists,
                "the surface has a tearing control already",
            );
            return;
        }
        data_init.init(id, Control(surface));
    }
}

impl Dispatch2<WpTearingControlV1, State> for Control {
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _control: &WpTearingControlV1,
        request: wp_tearing_control_v1::Request,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        // The hint takes hold at once, not with the next commit as the protocol says: a game
        // sets it once, before it draws.
        if let wp_tearing_control_v1::Request::SetPresentationHint { hint } = request {
            let asynchronous = matches!(hint, WEnum::Value(PresentationHint::Async));
            mark(&self.0, |data| {
                data.asynchronous.store(asynchronous, Ordering::SeqCst);
            });
        }
    }

    /// Without the control, the surface is as it was: it waits for the screen.
    fn destroyed(&self, _state: &mut State, _client: ClientId, _control: &WpTearingControlV1) {
        mark(&self.0, |data| {
            data.asynchronous.store(false, Ordering::SeqCst);
            data.controlled.store(false, Ordering::SeqCst);
        });
    }
}

#[cfg(test)]
mod tests;
