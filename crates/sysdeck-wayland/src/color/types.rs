// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a program says and reads of color, in values that are already checked.

pub use wayland_protocols::wp::color_management::v1::client::wp_color_manager_v1::{
    Primaries, TransferFunction,
};

/// The most names of one kind that are kept of what a compositor supports: the protocol has fewer
/// than thirty of each, so a longer list is a compositor that repeats itself.
pub(super) const MOST_NAMES: usize = 64;

/// What the compositor can be told, as it said when the manager was bound.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Supported {
    /// The compositor takes descriptions made of named values (`create_parametric_creator`).
    pub parametric: bool,
    /// The perceptual rendering intent, which every compositor that does color management has.
    pub perceptual: bool,
    /// The named primaries that a parametric description may use.
    pub primaries: Vec<Primaries>,
    /// The named transfer functions that a parametric description may use.
    pub transfers: Vec<TransferFunction>,
}

impl Supported {
    /// Whether a description of these named values can be made.
    pub fn takes(&self, primaries: Primaries, transfer: TransferFunction) -> bool {
        self.parametric
            && self.perceptual
            && self.primaries.contains(&primaries)
            && self.transfers.contains(&transfer)
    }
}

/// How bright a color volume is, in the units of the protocol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Luminance {
    /// The darkest, in cd/m² multiplied by 10 000.
    pub min: u32,
    /// The brightest, in cd/m².
    pub max: u32,
    /// The white of the reference, in cd/m².
    pub reference: u32,
}

impl Luminance {
    /// The darkest, in cd/m².
    pub fn min_nits(&self) -> f64 {
        f64::from(self.min) / 10_000.0
    }
}

/// What a compositor says an image looks like. A part it did not say, or said in a way that is not
/// understood (an ICC file, primaries given by coordinates), is `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Description {
    pub primaries: Option<Primaries>,
    pub transfer: Option<TransferFunction>,
    pub luminance: Option<Luminance>,
}

/// What a description is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// The description that the compositor prefers for a surface (the one of its screen).
    Preferred,
    /// The description of an output.
    Output,
}

/// Why a description was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The compositor does not support what was asked.
    Unsupported,
    /// The system cannot give it (a profile that cannot be read, for one).
    System,
    /// There is no output to describe.
    NoOutput,
    /// A reason that this version does not know.
    Other,
}

/// What a description of named values was refused for, before anything was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The compositor has not said what it supports yet: wait for the first round trip.
    NotKnown,
    /// It does not take these values.
    Unsupported,
}

#[cfg(test)]
mod tests;
