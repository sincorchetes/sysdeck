//! Telling that nobody is at the machine (`ext-idle-notify`), so that the session can lock it,
//! and not telling it while a window that is seen asks to be left on (`idle-inhibit`) or fills
//! its screen.
//!
//! Written here because the one of `smithay` needs the state to be the data of the event loop.
//! Input only notes when it happened: a timer asks that when it fires.

use std::time::{Duration, Instant};

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use smithay::reexports::wayland_protocols::ext::idle_notify::v1::server::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use smithay::reexports::wayland_protocols::ext::idle_notify::v1::server::ext_idle_notifier_v1::{
    self, ExtIdleNotifierV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New};
use smithay::utils::IsAlive;
use smithay::wayland::compositor::get_parent;
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::app::App;
use crate::state::State;
use quiet::{Verdict, verdict};

mod quiet;

/// More than the programs of a session ask for; further ones are never told anything.
const MOST: usize = 64;

pub struct Idle {
    events: LoopHandle<'static, App>,
    last_input: Instant,
    /// A window that is seen asks for the machine not to count as idle.
    held: bool,
    watches: Vec<Watch>,
    inhibitors: Vec<WlSurface>,
}

struct Watch {
    notification: ExtIdleNotificationV1,
    after: Duration,
    /// None once it was told the machine is idle.
    timer: Option<RegistrationToken>,
}

pub struct Notifier;
pub struct Asked;

impl Idle {
    pub fn new(display: &DisplayHandle, events: LoopHandle<'static, App>) -> Self {
        display.create_global::<State, ExtIdleNotifierV1, _>(1, Notifier);
        IdleInhibitManagerState::new::<State>(display);
        Self {
            events,
            last_input: Instant::now(),
            held: false,
            watches: Vec::new(),
            inhibitors: Vec::new(),
        }
    }

    /// Someone is there.
    pub fn activity(&mut self) {
        self.last_input = Instant::now();
        for watch in &mut self.watches {
            if watch.timer.is_none() {
                watch.notification.resumed();
                watch.timer = schedule(&self.events, &watch.notification, watch.after);
            }
        }
    }

    fn hold(&mut self, held: bool) {
        if self.held != held {
            self.held = held;
            // The time starts again when the video stops, not from the last key before it.
            self.activity();
        }
    }

    fn add(&mut self, notification: ExtIdleNotificationV1, after: Duration) {
        if self.watches.len() >= MOST {
            return;
        }
        let timer = schedule(&self.events, &notification, after);
        self.watches.push(Watch {
            notification,
            after,
            timer,
        });
    }

    fn forget(&mut self, notification: &ExtIdleNotificationV1) {
        self.watches.retain(|watch| {
            let gone = watch.notification == *notification;
            if gone && let Some(timer) = watch.timer {
                self.events.remove(timer);
            }
            !gone
        });
    }

    /// The timer of a notification fired.
    fn due(&mut self, notification: &ExtIdleNotificationV1) -> TimeoutAction {
        let (held, quiet) = (self.held, self.last_input.elapsed());
        let Some(watch) = self
            .watches
            .iter_mut()
            .find(|watch| watch.notification == *notification)
        else {
            return TimeoutAction::Drop;
        };
        match verdict(watch.after, quiet, held) {
            Verdict::Wait(more) => TimeoutAction::ToDuration(more),
            Verdict::Idle => {
                watch.notification.idled();
                watch.timer = None;
                TimeoutAction::Drop
            }
        }
    }
}

fn schedule(
    events: &LoopHandle<'static, App>,
    notification: &ExtIdleNotificationV1,
    after: Duration,
) -> Option<RegistrationToken> {
    let notification = notification.clone();
    let inserted = events.insert_source(Timer::from_duration(after), move |_, _, app| {
        app.state.idle.due(&notification)
    });
    inserted
        .inspect_err(|error| eprintln!("sysdeck-wm: could not watch for idleness: {error}"))
        .ok()
}

impl State {
    /// Looks at whether a window that asks to be left on is seen. Behind the lock none is.
    pub fn look_for_inhibitors(&mut self) {
        self.idle.inhibitors.retain(IsAlive::alive);
        let seen = !self.lock.is_locked()
            && (self.a_window_fills_its_screen()
                || self
                    .idle
                    .inhibitors
                    .iter()
                    .any(|surface| self.is_seen(surface)));
        self.idle.hold(seen);
    }

    /// A window that fills its screen counts as asking to be left on, as a video does: games
    /// do not ask for it, and the screen must not dim or lock under someone playing.
    fn a_window_fills_its_screen(&self) -> bool {
        self.windows.iter().any(|(id, window)| {
            self.fills_its_screen(*id) && self.space.elements().any(|shown| shown == window)
        })
    }

    fn is_seen(&self, surface: &WlSurface) -> bool {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        self.window_of(&root)
            .and_then(|id| self.windows.get(&id))
            .is_some_and(|window| self.space.elements().any(|shown| shown == window))
    }
}

impl IdleInhibitHandler for State {
    fn inhibit(&mut self, surface: WlSurface) {
        if self.idle.inhibitors.len() < MOST {
            self.idle.inhibitors.push(surface);
        }
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        let found = self.idle.inhibitors.iter().position(|one| *one == surface);
        if let Some(at) = found {
            self.idle.inhibitors.swap_remove(at);
        }
    }
}

impl GlobalDispatch2<ExtIdleNotifierV1, State> for Notifier {
    fn bind(
        &self,
        _state: &mut State,
        _display: &DisplayHandle,
        _client: &Client,
        resource: New<ExtIdleNotifierV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, Notifier);
    }
}

impl Dispatch2<ExtIdleNotifierV1, State> for Notifier {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &ExtIdleNotifierV1,
        request: ext_idle_notifier_v1::Request,
        _display: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        // There is one seat, ours.
        if let ext_idle_notifier_v1::Request::GetIdleNotification { id, timeout, .. } = request {
            let notification = data_init.init(id, Asked);
            let after = Duration::from_millis(u64::from(timeout));
            state.idle.add(notification, after);
        }
    }
}

impl Dispatch2<ExtIdleNotificationV1, State> for Asked {
    // The only request is to destroy it.
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &ExtIdleNotificationV1,
        _request: ext_idle_notification_v1::Request,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, resource: &ExtIdleNotificationV1) {
        state.idle.forget(resource);
    }
}
