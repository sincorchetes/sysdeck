//! The places among the restores that go on at once.

use std::collections::HashSet;
use std::sync::Mutex;

use crate::restore_error::RestoreError;

/// One restore for each person (the set of people who have one), and two in all: the unit of the class
/// takes four connections, and two are left for the lists.
const IN_ALL: usize = 2;

/// The places among the restores that go on at once: one for each person, and two in all.
#[derive(Default)]
pub struct Places(Mutex<HashSet<u32>>);

/// A place, given back when this is dropped, whichever way the call ends (it is a guard).
pub struct Place<'a> {
    places: &'a Places,
    uid: u32,
}

impl Places {
    /// A place for `uid`, or `Busy` at once: nobody waits in a queue.
    pub fn take(&self, uid: u32) -> Result<Place<'_>, RestoreError> {
        let mut people = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if people.len() >= IN_ALL || !people.insert(uid) {
            return Err(RestoreError::Busy(
                "there is no place for one more restore".into(),
            ));
        }
        Ok(Place { places: self, uid })
    }

    /// How many restores are going.
    pub fn going(&self) -> usize {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut people = self
            .places
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        people.remove(&self.uid);
    }
}
