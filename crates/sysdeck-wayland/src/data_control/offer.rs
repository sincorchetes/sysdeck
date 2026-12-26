// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a program offers to be copied: the types it can give, and the reading of one of them.

use std::os::fd::BorrowedFd;
use std::sync::{Mutex, MutexGuard, PoisonError};

use wayland_client::Proxy;
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_offer_v1::ZwlrDataControlOfferV1;

/// The most types that are kept of an offer: a program that offers more has the rest left out.
pub const MOST_TYPES: usize = 256;

/// The longest type that is kept, in bytes: a longer name is not a type, and is left out.
pub const LONGEST_TYPE: usize = 255;

/// The user data of an offer: the types that arrived so far.
#[derive(Default)]
pub struct OfferData {
    types: Mutex<Vec<String>>,
}

impl OfferData {
    /// Keeps a type that was offered, if it is short enough, not there already, and there is room.
    pub(super) fn add(&self, mime_type: String) {
        let mut types = self.lock();
        if mime_type.len() <= LONGEST_TYPE
            && types.len() < MOST_TYPES
            && !types.contains(&mime_type)
        {
            types.push(mime_type);
        }
    }

    fn types(&self) -> Vec<String> {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<String>> {
        // A list that was written whole is still good if the holder panicked.
        self.types.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The type asked for is not one that the offer has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotOffered;

/// What a program has put in the clipboard. Dropping it lets the compositor forget the offer.
pub struct Offer {
    object: ZwlrDataControlOfferV1,
}

impl Offer {
    pub(super) fn new(object: ZwlrDataControlOfferV1) -> Self {
        Self { object }
    }

    /// The types that were offered, in the order they came, at most `MOST_TYPES` of at most
    /// `LONGEST_TYPE` bytes.
    pub fn mime_types(&self) -> Vec<String> {
        self.object
            .data::<OfferData>()
            .map(OfferData::types)
            .unwrap_or_default()
    }

    /// Asks the program that owns the offer to write `mime_type` into `fd`. Only a type that the
    /// offer has is asked for: what is not there is not sent to the compositor.
    pub fn receive(&self, mime_type: &str, fd: BorrowedFd<'_>) -> Result<(), NotOffered> {
        if !self.mime_types().iter().any(|offered| offered == mime_type) {
            return Err(NotOffered);
        }
        self.object.receive(mime_type.to_owned(), fd);
        Ok(())
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        self.object.destroy();
    }
}
