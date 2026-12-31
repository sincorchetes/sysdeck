//! Drawing a monitor late in its refresh, so a frame shows what changed until just before it is
//! seen, and not what had changed right after the one before. Asked for with
//! `SYSDECK_WM_LATE_RENDER`, the milliseconds before the vblank that a frame is drawn; off by
//! default, until it is measured on a card.
//!
//! A frame that is seen a vblank later than it was meant for doubles the budget, up to a whole
//! refresh, which is drawing at once as with no late drawing at all; after `SHRINK_AFTER` frames
//! in a row on time it is halved again, back to the one asked for.

use std::env;
use std::ffi::OsStr;
use std::time::Duration;

const VARIABLE: &str = "SYSDECK_WM_LATE_RENDER";
/// The most that may be asked for, in milliseconds: a refresh at 20 Hz.
const MAX_BUDGET_MS: u64 = 50;
/// Frames on time in a row after which a budget that grew is halved.
const SHRINK_AFTER: u32 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Late {
    /// How long before the vblank a frame is drawn, as asked for.
    asked: Duration,
    /// The one used now: the asked one, or more after a frame came late.
    budget: Duration,
    /// The vblank the frame being waited for is meant for.
    aimed: Option<Duration>,
    /// Frames seen on time in a row since the budget last changed.
    on_time: u32,
}

impl Late {
    /// What the environment asks for; nothing if it asks for nothing or for what cannot be.
    pub fn from_env() -> Option<Self> {
        let value = env::var_os(VARIABLE)?;
        let late = Self::from_value(&value);
        if late.is_none() {
            eprintln!(
                "sysdeck-wm: {VARIABLE} is the milliseconds before the vblank, 1 to {MAX_BUDGET_MS}"
            );
        }
        late
    }

    fn from_value(value: &OsStr) -> Option<Self> {
        let millis: u64 = value.to_str()?.trim().parse().ok()?;
        let budget = Duration::from_millis(millis);
        (1..=MAX_BUDGET_MS).contains(&millis).then_some(Self {
            asked: budget,
            budget,
            aimed: None,
            on_time: 0,
        })
    }

    /// A frame was seen at `seen` on a monitor whose refresh lasts `refresh`, and it is `now`, by
    /// the monotonic clock. How long to wait before the next frame is drawn; none to draw it at
    /// once.
    pub fn seen(&mut self, seen: Duration, refresh: Duration, now: Duration) -> Option<Duration> {
        self.judge(seen, refresh);
        let next = seen.checked_add(refresh)?;
        self.aimed = Some(next);
        if self.budget >= refresh {
            return None;
        }
        let draw_at = next.checked_sub(self.budget)?;
        draw_at.checked_sub(now).filter(|wait| !wait.is_zero())
    }

    /// The monitor was drawn at `now`, and a frame was `queued` or not. A frame queued after the
    /// vblank it was meant for, or none, says nothing of the budget.
    pub fn drawn(&mut self, now: Duration, queued: bool) {
        if !queued || self.aimed.is_some_and(|aimed| now >= aimed) {
            self.aimed = None;
        }
    }

    /// Whether the frame meant for a vblank came on it: one more than half a refresh after it is
    /// a refresh late.
    fn judge(&mut self, seen: Duration, refresh: Duration) {
        let Some(aimed) = self.aimed.take() else {
            return;
        };
        if seen.saturating_sub(aimed).saturating_mul(2) > refresh {
            self.budget = self.budget.saturating_mul(2).min(refresh);
            self.on_time = 0;
            return;
        }
        self.on_time = self.on_time.saturating_add(1);
        if self.on_time >= SHRINK_AFTER && self.budget > self.asked {
            let half = self.budget.checked_div(2).unwrap_or(self.asked);
            self.budget = half.max(self.asked);
            self.on_time = 0;
        }
    }
}

#[cfg(test)]
mod tests;
