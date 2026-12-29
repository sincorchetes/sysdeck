//! Knows when the outputs are not the ones that are shown.
//!
//! The kernel updates what it knows of a connector when one is plugged or unplugged, so looking at it
//! (`output::find_all` without `probe`) is a read of what it keeps, and costs nothing: that is what the loop
//! does at each tick. A change is a rebuild of the wall, once. A rebuild that fails is not tried again until the
//! outputs change again, so a screen that cannot be used does not make the kiosk try every second.

use crate::output::Key;

pub struct Plug {
    seen: Vec<Key>,
}

impl Plug {
    /// Starts from the outputs that are shown.
    pub fn new(seen: Vec<Key>) -> Self {
        Self { seen }
    }

    /// Whether `now` is not what was seen last, which it then is.
    pub fn changed(&mut self, now: Vec<Key>) -> bool {
        if now == self.seen {
            return false;
        }
        self.seen = now;
        true
    }
}

#[cfg(test)]
mod tests;
