//! The timers of a card: the one that asks the programs for frames when nothing changed, the one
//! that draws a monitor again after a draw failed, and the one that lets it be drawn late.

use std::time::Duration;

use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::drm::control::{connector, crtc};
use sysdeck_compositor::utils::{Clock, Monotonic};

use super::{Tty, ask_for_frames};
use crate::state::State;
use crate::timing::lasts;

/// How long a program waits for its next frame when nothing on the screen changed.
const IDLE_FRAME: Duration = Duration::from_millis(16);

impl Tty {
    /// The monitor shows exactly what it is told, so the programs are asked for a frame later: they
    /// would not draw otherwise.
    pub(super) fn ask_for_frames_later(&mut self, connector: connector::Handle) {
        let index = self.index;
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.connector == connector) else {
            return;
        };
        if monitor.waiting {
            return;
        }
        let timer = Timer::from_duration(IDLE_FRAME);
        let inserted = self.events.insert_source(timer, move |_, _, app| {
            app.on_card(index, |card, state| {
                let found = card.monitors.iter_mut().find(|m| m.connector == connector);
                if let Some(monitor) = found {
                    monitor.waiting = false;
                    ask_for_frames(state, &monitor.output, None);
                }
            });
            TimeoutAction::Drop
        });
        monitor.waiting = inserted.is_ok();
    }

    /// A draw failed: the monitor is drawn again after `wait`, once for all the failures that come
    /// before it. The loop draws what is marked as changed after each wake.
    pub(super) fn draw_again_in(&mut self, connector: connector::Handle, wait: Duration) {
        let index = self.index;
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.connector == connector) else {
            return;
        };
        if monitor.retrying {
            return;
        }
        let timer = Timer::from_duration(wait);
        let inserted = self.events.insert_source(timer, move |_, _, app| {
            app.on_card(index, |card, _| {
                let found = card.monitors.iter_mut().find(|m| m.connector == connector);
                if let Some(monitor) = found {
                    monitor.retrying = false;
                    monitor.dirty = true;
                }
            });
            TimeoutAction::Drop
        });
        monitor.retrying = inserted.is_ok();
    }

    /// The frame on a monitor was `seen` (by the clock of the card): if it is drawn late, the next
    /// one waits until its budget before the vblank after. Not while a window tears, which wants
    /// its frame at once.
    pub(super) fn hold(&mut self, crtc: crtc::Handle, seen: Option<Duration>, state: &State) {
        let index = self.index;
        let Some(monitor) = self.monitors.iter_mut().find(|m| m.crtc == crtc) else {
            return;
        };
        let refresh = monitor
            .output
            .current_mode()
            .and_then(|mode| lasts(mode.refresh));
        let (Some(late), Some(seen), Some(refresh)) = (&mut monitor.late, seen, refresh) else {
            return;
        };
        if monitor.holding || state.wants_tearing(&monitor.output) {
            return;
        }
        let Some(wait) = late.seen(seen, refresh, monotonic_now()) else {
            return;
        };
        let connector = monitor.connector;
        let inserted = self
            .events
            .insert_source(Timer::from_duration(wait), move |_, _, app| {
                app.on_card(index, |card, _| {
                    let found = card.monitors.iter_mut().find(|m| m.connector == connector);
                    if let Some(monitor) = found {
                        monitor.holding = false;
                    }
                });
                TimeoutAction::Drop
            });
        monitor.holding = inserted.is_ok();
    }
}

/// Now, by the clock the card says its vblanks with.
pub(super) fn monotonic_now() -> Duration {
    Duration::from(Clock::<Monotonic>::new().now())
}
