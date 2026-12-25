//! The timers of a card: the one that asks the programs for frames when nothing changed, and the
//! one that draws a monitor again after a draw failed.

use std::time::Duration;

use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::drm::control::connector;

use super::{Tty, ask_for_frames};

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
}
