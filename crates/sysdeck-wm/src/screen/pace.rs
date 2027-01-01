//! How the window with the keyboard keeps pace with the screen, told under `SYSDECK_WM_TIMINGS`:
//! a window shown by a plane with no drawing can still come to the screen less often than the
//! screen refreshes, and from the outside it looks the same whether the program answered late,
//! made its buffers again (as it does when the formats it is told change), or we drew without it.

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Instant;

use sysdeck_compositor::reexports::wayland_server::backend::ObjectId;
use sysdeck_compositor::wayland::compositor::SurfaceData;

use super::samples::Samples;

/// How many of the last buffers are remembered: more than a program keeps in its swapchain.
const REMEMBERED: usize = 16;

#[derive(Default)]
pub struct Pace {
    /// When the window was asked for a frame that it has not answered yet.
    asked_at: Option<Instant>,
    /// From the ask to the commit that answers it.
    answers: Samples,
    buffers: Recent<ObjectId>,
    new_buffers: u64,
    feedback_changes: u64,
    unchanged_draws: u64,
}

impl Pace {
    /// The window was asked for a frame: the wait counts from the first ask it has not answered.
    pub fn asked(&mut self, now: Instant) {
        self.asked_at.get_or_insert(now);
    }

    /// The window committed, with `buffer` attached if it has one.
    pub fn committed(&mut self, buffer: Option<ObjectId>, now: Instant) {
        if let Some(asked) = self.asked_at.take() {
            self.answers.add(now.saturating_duration_since(asked));
        }
        if buffer.is_some_and(|buffer| self.buffers.is_new(buffer)) {
            self.new_buffers = self.new_buffers.saturating_add(1);
        }
    }

    /// The window was told other formats than the last ones, `changes` times in this frame.
    pub fn feedback_changed(&mut self, changes: u64) {
        self.feedback_changes = self.feedback_changes.saturating_add(changes);
    }

    /// A monitor was drawn and nothing had changed on it.
    pub fn unchanged_draw(&mut self) {
        self.unchanged_draws = self.unchanged_draws.saturating_add(1);
    }

    pub fn summary(&self) -> String {
        format!(
            "pace: asked_to_commit {} | new_buffers {} feedback_changes {} unchanged_draws {}",
            self.answers.spread().told(),
            self.new_buffers,
            self.feedback_changes,
            self.unchanged_draws
        )
    }
}

/// Which feedback a surface was told last: the scanout one or the one to draw with (the one it
/// starts with).
struct ScanoutChosen(Cell<bool>);

/// Whether telling `data` the scanout feedback (or not) changes what it was told last, which is
/// when the feedback is sent to the program again.
pub fn feedback_switched(data: &SurfaceData, scanout: bool) -> bool {
    data.data_map
        .insert_if_missing(|| ScanoutChosen(Cell::new(false)));
    data.data_map
        .get::<ScanoutChosen>()
        .is_some_and(|chosen| switched(&chosen.0, scanout))
}

fn switched(last: &Cell<bool>, scanout: bool) -> bool {
    last.replace(scanout) != scanout
}

/// The last few things seen, to tell a new one from one seen again.
struct Recent<T> {
    seen: VecDeque<T>,
}

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Self {
            seen: VecDeque::new(),
        }
    }
}

impl<T: PartialEq> Recent<T> {
    fn is_new(&mut self, item: T) -> bool {
        if self.seen.contains(&item) {
            return false;
        }
        if self.seen.len() >= REMEMBERED {
            self.seen.pop_front();
        }
        self.seen.push_back(item);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_swapchain_used_again_makes_no_new_buffers() {
        let mut recent = Recent::default();
        let first: Vec<bool> = [1, 2, 3, 1, 2, 3, 1]
            .into_iter()
            .map(|b| recent.is_new(b))
            .collect();
        assert_eq!(first, [true, true, true, false, false, false, false]);
    }

    #[test]
    fn a_buffer_forgotten_long_ago_counts_as_new() {
        let mut recent = Recent::default();
        for buffer in 0..=REMEMBERED {
            assert!(recent.is_new(buffer));
        }
        assert!(recent.is_new(0), "the oldest was forgotten");
        assert!(!recent.is_new(REMEMBERED));
    }

    #[test]
    fn only_a_change_of_feedback_is_counted() {
        let last = Cell::new(false);
        let told: Vec<bool> = [false, true, true, false, false]
            .into_iter()
            .map(|scanout| switched(&last, scanout))
            .collect();
        assert_eq!(told, [false, true, false, true, false]);
    }

    #[test]
    fn the_wait_counts_from_the_first_ask_not_answered() {
        let start = Instant::now();
        let at = |micros| {
            start
                .checked_add(Duration::from_micros(micros))
                .unwrap_or(start)
        };
        let mut pace = Pace::default();
        pace.asked(at(0));
        pace.asked(at(500));
        pace.committed(None, at(2_000));
        // A commit with no ask before it waited for nothing.
        pace.committed(None, at(3_000));
        pace.unchanged_draw();
        pace.feedback_changed(2);
        assert_eq!(
            pace.summary(),
            "pace: asked_to_commit n 1 median_us 2000 p99_us 2000 max_us 2000 \
             | new_buffers 0 feedback_changes 2 unchanged_draws 1"
        );
    }
}
