//! The color of a monitor, with no screen, no socket and no dependency: the temperature of the
//! night light and its schedule, the curve (`vcgt`) of an ICC profile, and the table of gamma
//! that is built from both for the compositor to give the graphics card.
//!
//! What is read from a file is untrusted: sizes and counts are checked before anything is
//! allocated, and what is malformed is an error, never a panic.

#![forbid(unsafe_code)]

mod edid;
mod files;
mod gamut;
mod icc;
mod night;
mod ramp;
mod temperature;
mod wish;

pub use edid::{
    Display, EdidError, Eotfs, Hdr, MAX_BYTES as MAX_EDID_BYTES, Primaries, parse as parse_edid,
};
pub use files::{MAX_FILE_BYTES, config_file, read, read_bounded, write};
pub use gamut::{Matrix, after_matrix, decoding, matrix as gamut_matrix, words as matrix_words};
pub use icc::{Curve, IccError, MAX_PROFILE_BYTES, vcgt};
pub use night::{MINUTES_PER_DAY, NightLight, minute_of_day};
pub use ramp::{MAX_RAMP, Ramp};
pub use temperature::{Kelvin, NEUTRAL};
pub use wish::{MAX_PROFILES, Profile, Wish, format_clock, parse, parse_clock, render};
