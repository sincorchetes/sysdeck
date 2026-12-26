// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What each object of the protocol carries with it (its user data).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use wayland_protocols::wp::color_management::v1::client::wp_color_management_surface_v1::WpColorManagementSurfaceV1;

use super::types::{Description, Subject, Supported};

/// The most descriptions that are asked for at once on one watch. A compositor that changes the
/// preferred description faster than that is answered when it has caught up: it says again.
pub(super) const MOST_IN_FLIGHT: usize = 8;

/// A place among those that a watch may use at once; the place is given back when it is dropped.
pub struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(count: &Arc<AtomicUsize>) -> Option<Self> {
        let before = count.fetch_add(1, Ordering::AcqRel);
        if before < MOST_IN_FLIGHT {
            Some(Self(Arc::clone(count)))
        } else {
            count.fetch_sub(1, Ordering::AcqRel);
            None
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What a watch of an output or of a surface carries: what the program calls it by, and how many
/// descriptions are being asked for.
pub struct Watch<T> {
    pub(super) tag: T,
    in_flight: Arc<AtomicUsize>,
}

impl<T: Clone> Watch<T> {
    pub fn new(tag: T) -> Self {
        Self {
            tag,
            in_flight: Arc::default(),
        }
    }

    /// The question for the next description, if the watch has a place left.
    pub(super) fn ask(&self, subject: Subject) -> Option<Query<T>> {
        Some(Query {
            tag: self.tag.clone(),
            subject,
            then: Then::Read,
            _place: Some(Place::take(&self.in_flight)?),
        })
    }
}

/// What is done with a description once it is ready.
pub(super) enum Then {
    /// Read what it says (`get_information`).
    Read,
    /// Put it on a surface, and let it go.
    SetOn(WpColorManagementSurfaceV1),
}

/// The user data of a description that was asked for.
pub struct Query<T> {
    pub(super) tag: T,
    pub(super) subject: Subject,
    pub(super) then: Then,
    _place: Option<Place>,
}

impl<T> Query<T> {
    /// A description of named values, made to be set on `surface`.
    pub(super) fn to_set(tag: T, surface: WpColorManagementSurfaceV1) -> Self {
        Self {
            tag,
            subject: Subject::Preferred,
            then: Then::SetOn(surface),
            _place: None,
        }
    }
}

/// The user data of the information of a description: what it says, as it arrives.
pub struct Info<T> {
    pub(super) tag: T,
    pub(super) subject: Subject,
    building: Mutex<Description>,
}

impl<T> Info<T> {
    pub(super) fn new(tag: T, subject: Subject) -> Self {
        Self {
            tag,
            subject,
            building: Mutex::default(),
        }
    }

    pub(super) fn say(&self, apply: impl FnOnce(&mut Description)) {
        apply(&mut lock(&self.building));
    }

    pub(super) fn said(&self) -> Description {
        *lock(&self.building)
    }
}

/// The user data of the manager: what the compositor supports, as it arrives and once it is all there.
#[derive(Default)]
pub struct ManagerData {
    arriving: Mutex<Supported>,
    known: Mutex<Option<Supported>>,
}

impl ManagerData {
    pub(super) fn arrive(&self, apply: impl FnOnce(&mut Supported)) {
        apply(&mut lock(&self.arriving));
    }

    /// Everything was sent: what arrived is now what the compositor supports.
    pub(super) fn complete(&self) -> Supported {
        let all = std::mem::take(&mut *lock(&self.arriving));
        *lock(&self.known) = Some(all.clone());
        all
    }

    pub(super) fn known(&self) -> Option<Supported> {
        lock(&self.known).clone()
    }
}

/// A lock whose holder panicked still holds a value that was written whole: it is used.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
