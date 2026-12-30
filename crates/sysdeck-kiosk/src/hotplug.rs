//! The devices of input that appear after the kiosk started: a keyboard plugged in at the login
//! screen, or one plugged in again. `/dev/input` is listed again, at most once a tick, and what was
//! not there the time before is given to libinput (audit of 2026-12-30, S-09: the list was read once
//! at start, so a keyboard plugged in later was never read). No inotify and no udev: one more
//! listing of a folder, with no new descriptor held.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// No more devices than this are tried: a device that makes nodes without end does not make the
/// kiosk try them without end.
pub const MOST: usize = 64;

/// How often the folder is listed again.
pub const EVERY: Duration = Duration::from_secs(1);

/// What was in the folder the last time it was listed, and when that was.
pub struct Hotplug {
    listed: Vec<PathBuf>,
    last: Instant,
}

impl Hotplug {
    /// What was found at start, which was already tried.
    pub fn new(listed: Vec<PathBuf>, now: Instant) -> Self {
        let mut listed = listed;
        listed.truncate(MOST);
        Self { listed, last: now }
    }

    /// Whether it is time to list the folder again.
    pub fn due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last) >= EVERY
    }

    /// Takes a new listing: says the nodes that were not in the last one, in its order. A node that
    /// went away and came back (a keyboard unplugged and plugged in again) is new again; one that
    /// stayed is not tried twice, so a device that libinput let go (it is no keyboard) is left.
    pub fn fresh(&mut self, listed: Vec<PathBuf>, now: Instant) -> Vec<PathBuf> {
        let mut listed = listed;
        listed.truncate(MOST);
        let fresh = listed
            .iter()
            .filter(|node| !self.listed.contains(node))
            .cloned()
            .collect();
        self.listed = listed;
        self.last = now;
        fresh
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

    use super::*;

    fn nodes(numbers: &[u32]) -> Vec<PathBuf> {
        numbers
            .iter()
            .map(|n| PathBuf::from(format!("/dev/input/event{n}")))
            .collect()
    }

    #[test]
    fn what_was_there_at_start_is_not_tried_again_and_what_is_new_is() {
        let start = Instant::now();
        let mut plug = Hotplug::new(nodes(&[0, 1]), start);
        assert_eq!(plug.fresh(nodes(&[0, 1, 7]), start), nodes(&[7]));
        assert_eq!(plug.fresh(nodes(&[0, 1, 7]), start), nodes(&[]));
    }

    #[test]
    fn a_node_that_went_away_and_came_back_is_tried_again() {
        let start = Instant::now();
        let mut plug = Hotplug::new(nodes(&[0, 3]), start);
        assert_eq!(plug.fresh(nodes(&[0]), start), nodes(&[]));
        assert_eq!(plug.fresh(nodes(&[0, 3]), start), nodes(&[3]));
    }

    #[test]
    fn the_folder_is_listed_again_once_a_tick_and_not_before() {
        let start = Instant::now();
        let mut plug = Hotplug::new(Vec::new(), start);
        assert!(!plug.due(start));
        assert!(!plug.due(start + EVERY - Duration::from_millis(1)));
        assert!(plug.due(start + EVERY));
        let later = start + EVERY * 3;
        plug.fresh(Vec::new(), later);
        assert!(!plug.due(later));
        assert!(plug.due(later + EVERY));
    }

    #[test]
    fn no_more_than_the_most_are_tried() {
        let start = Instant::now();
        let many: Vec<u32> = (0..200).collect();
        let mut plug = Hotplug::new(Vec::new(), start);
        let fresh = plug.fresh(nodes(&many), start);
        assert_eq!(fresh.len(), MOST);
        assert_eq!(fresh[MOST - 1], nodes(&[63])[0]);
        let at_start = Hotplug::new(nodes(&many), start);
        assert_eq!(at_start.listed.len(), MOST);
    }
}
