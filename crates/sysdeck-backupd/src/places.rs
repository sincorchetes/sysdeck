//! The places among the restores that go on at once.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use crate::restore_error::RestoreError;

/// One restore for each person (the set of people who have one), and two in all: the unit of the class
/// takes four connections, and two are left for the lists.
const IN_ALL: usize = 2;

type People = Arc<Mutex<HashSet<u32>>>;

/// The places among the restores that go on at once: one for each person, and two in all.
#[derive(Default, Clone)]
pub struct Places(People);

/// A place, given back when this is dropped, whichever way the restore ends (it is a guard). It
/// belongs to no call: the task of a restore holds it until the class is gone.
pub struct Place {
    people: People,
    uid: u32,
}

fn locked(people: &People) -> std::sync::MutexGuard<'_, HashSet<u32>> {
    people
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Places {
    /// A place for `uid`, or `Busy` at once: nobody waits in a queue.
    pub fn take(&self, uid: u32) -> Result<Place, RestoreError> {
        let mut people = locked(&self.0);
        if people.len() >= IN_ALL || !people.insert(uid) {
            return Err(RestoreError::Busy(
                "there is no place for one more restore".into(),
            ));
        }
        Ok(Place {
            people: Arc::clone(&self.0),
            uid,
        })
    }

    /// How many restores are going.
    pub fn going(&self) -> usize {
        locked(&self.0).len()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        locked(&self.people).remove(&self.uid);
    }
}
