//! Which connection each notification is of (finding A-50 of the audit of 2026-12-29).
//!
//! The ids are a counter that anyone can follow, and `Notify` took `replaces_id` and
//! `CloseNotification` took any id as they came: a program put its own words in the place of
//! another's notification, whose click then went to the other program, or closed it. A
//! notification is now replaced and closed only by the connection that showed it, and what is
//! said of it is said to that connection alone.

use std::collections::BTreeMap;

/// Notifications whose owner is kept; past it, the oldest is forgotten (and is then nobody's to
/// replace or close).
pub const MOST: usize = 256;

#[derive(Default)]
pub struct Owners(BTreeMap<u32, String>);

impl Owners {
    /// The id that a notification of `sender` is shown under: `wanted` if it is one of the
    /// sender's own, or `new` (which the counter gives) if it is not, or is zero.
    pub fn take(&mut self, sender: &str, wanted: u32, new: impl FnOnce() -> u32) -> u32 {
        if wanted != 0 && self.is_of(wanted, sender) {
            return wanted;
        }
        let id = new();
        self.0.insert(id, sender.to_owned());
        while self.0.len() > MOST {
            self.0.pop_first();
        }
        id
    }

    /// Whether the notification `id` is of `sender`.
    pub fn is_of(&self, id: u32, sender: &str) -> bool {
        self.0.get(&id).is_some_and(|owner| owner == sender)
    }

    /// The connection that showed `id`, if it is known.
    pub fn of(&self, id: u32) -> Option<&str> {
        self.0.get(&id).map(String::as_str)
    }

    /// The notification is gone.
    pub fn forget(&mut self, id: u32) {
        self.0.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_is_replaced_only_by_the_connection_that_showed_it() {
        let mut owners = Owners::default();
        let mut next = 0;
        let mut counter = || {
            next += 1;
            next
        };
        let mine = owners.take(":1.7", 0, &mut counter);
        assert_eq!(owners.take(":1.7", mine, &mut counter), mine, "its own");
        let theirs = owners.take(":1.9", mine, &mut counter);
        assert_ne!(theirs, mine, "another's is a new one");
        assert!(owners.is_of(mine, ":1.7") && !owners.is_of(mine, ":1.9"));
        assert_eq!(owners.of(theirs), Some(":1.9"));
        // An id nobody holds is a new one too.
        assert_ne!(owners.take(":1.7", 999, &mut counter), 999);
        owners.forget(mine);
        assert_eq!(owners.of(mine), None);
    }

    #[test]
    fn only_so_many_are_kept_and_the_oldest_goes() {
        let mut owners = Owners::default();
        let mut next = 0;
        for _ in 0..=MOST {
            owners.take(":1.7", 0, || {
                next += 1;
                next
            });
        }
        assert_eq!(owners.of(1), None, "the oldest went");
        assert_eq!(owners.of(2), Some(":1.7"));
    }
}
