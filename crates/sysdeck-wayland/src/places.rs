// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A limit on how many of something are alive at once, for what a compositor makes us hold (the
//! descriptions being asked for, the workspaces it announces): a place is taken when one is kept
//! and given back when it is dropped.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// How many places are taken, and how many there may be.
#[derive(Clone)]
pub struct Places {
    taken: Arc<AtomicUsize>,
    most: usize,
}

impl Places {
    pub fn new(most: usize) -> Self {
        Self {
            taken: Arc::default(),
            most,
        }
    }

    /// A place, if there is one left.
    pub fn take(&self) -> Option<Place> {
        let before = self.taken.fetch_add(1, Ordering::AcqRel);
        if before < self.most {
            Some(Place(Arc::clone(&self.taken)))
        } else {
            self.taken.fetch_sub(1, Ordering::AcqRel);
            None
        }
    }
}

/// A place that was taken; it is given back when it is dropped.
pub struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What an object that a compositor made carries: the place it holds, if it was admitted. What is
/// not admitted is destroyed and what it says is not looked at.
#[derive(Default)]
pub struct Admitted {
    place: Mutex<Option<Place>>,
}

impl Admitted {
    /// Keeps `place`, if there was one; says whether the object is admitted.
    pub fn admit(&self, place: Option<Place>) -> bool {
        let admitted = place.is_some();
        *self.place.lock().unwrap_or_else(PoisonError::into_inner) = place;
        admitted
    }

    pub fn is_admitted(&self) -> bool {
        self.place
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_only_so_many_places_and_a_dropped_one_is_free_again() {
        let places = Places::new(2);
        let first = places.take();
        let second = places.take();
        assert!(first.is_some() && second.is_some());
        assert!(places.take().is_none());
        assert!(places.take().is_none());
        drop(first);
        assert!(places.take().is_some());
    }

    #[test]
    fn no_places_at_all_gives_none() {
        assert!(Places::new(0).take().is_none());
    }
}
