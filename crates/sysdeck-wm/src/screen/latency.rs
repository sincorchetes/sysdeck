//! From a key to the screen: how long a frame took to leave after the input that asked for it, and
//! how long it then waited for the monitor. Three clocks of the same kind (`CLOCK_MONOTONIC`)
//! are compared: the one we read when the input arrives, the one when the frame is handed to the
//! kernel and the one the card puts on the vblank that shows it.
//!
//! When several inputs come before a frame, the first one counts: it is the worst wait. An input
//! older than `STALE` when a frame leaves is not what that frame was for (it made none, or its
//! frame was already shown), so it is counted apart and kept out of the figures.

use std::time::Duration;

use sysdeck_compositor::backend::drm::{DrmEventMetadata, DrmEventTime};
use sysdeck_compositor::utils::{Clock, Monotonic};

use super::samples::Samples;

/// Older than this, an input is not the reason of the frame that finds it waiting.
const STALE: Duration = Duration::from_millis(250);

/// What a frame handed to the kernel remembers until the monitor shows it.
pub struct Mark {
    input: Option<Duration>,
    commit: Duration,
}

pub struct Latency {
    clock: Clock<Monotonic>,
    /// The first input since the last frame left.
    input: Option<Duration>,
    input_to_commit: Samples,
    commit_to_vblank: Samples,
    input_to_vblank: Samples,
    /// Frames that left with no input waiting.
    without_input: u64,
    /// Inputs that were too old to be what a frame was for.
    stale: u64,
    /// Frames whose vblank came with a clock that is not the monotonic one.
    clock_skipped: u64,
    /// Frames whose vblank came before the frame left, so one of the clocks is not to be trusted.
    out_of_range: u64,
}

impl Latency {
    pub fn new() -> Self {
        Self {
            clock: Clock::new(),
            input: None,
            input_to_commit: Samples::default(),
            commit_to_vblank: Samples::default(),
            input_to_vblank: Samples::default(),
            without_input: 0,
            stale: 0,
            clock_skipped: 0,
            out_of_range: 0,
        }
    }

    /// Something the user did arrived.
    pub fn input(&mut self) {
        let now = Duration::from(self.clock.now());
        self.input_at(now);
    }

    /// A frame is handed to the kernel.
    pub fn committed(&mut self) -> Mark {
        let now = Duration::from(self.clock.now());
        self.committed_at(now)
    }

    /// The monitor shows the frame that `mark` came from.
    pub fn shown(&mut self, mark: Mark, when: Option<DrmEventMetadata>) {
        self.shown_at(mark, when.and_then(|metadata| vblank_time(metadata.time)));
    }

    fn input_at(&mut self, at: Duration) {
        self.input.get_or_insert(at);
    }

    fn committed_at(&mut self, at: Duration) -> Mark {
        let input = match self.input.take() {
            Some(input) if at.checked_sub(input).is_some_and(|age| age <= STALE) => Some(input),
            Some(_) => {
                self.stale = self.stale.saturating_add(1);
                None
            }
            None => {
                self.without_input = self.without_input.saturating_add(1);
                None
            }
        };
        if let Some(input) = input {
            self.input_to_commit.add(at.saturating_sub(input));
        }
        Mark { input, commit: at }
    }

    fn shown_at(&mut self, mark: Mark, vblank: Option<Duration>) {
        let Some(vblank) = vblank else {
            self.clock_skipped = self.clock_skipped.saturating_add(1);
            return;
        };
        let Some(waited) = vblank.checked_sub(mark.commit) else {
            self.out_of_range = self.out_of_range.saturating_add(1);
            return;
        };
        self.commit_to_vblank.add(waited);
        if let Some(input) = mark.input {
            self.input_to_vblank.add(vblank.saturating_sub(input));
        }
    }

    #[cfg(test)]
    pub fn has_input_waiting(&self) -> bool {
        self.input.is_some()
    }

    pub fn summary(&self) -> String {
        format!(
            "latency: input_to_commit {} | commit_to_vblank {} | input_to_vblank {} | \
             without_input {} stale_input {} clock_skipped {} out_of_range {}",
            self.input_to_commit.spread().told(),
            self.commit_to_vblank.spread().told(),
            self.input_to_vblank.spread().told(),
            self.without_input,
            self.stale,
            self.clock_skipped,
            self.out_of_range
        )
    }
}

/// When the card says a frame was shown, if it says it with the monotonic clock and says it.
pub(super) fn vblank_time(time: DrmEventTime) -> Option<Duration> {
    match time {
        DrmEventTime::Monotonic(time) => Some(time).filter(|time| !time.is_zero()),
        DrmEventTime::Realtime(_) => None,
    }
}

#[cfg(test)]
mod tests;
