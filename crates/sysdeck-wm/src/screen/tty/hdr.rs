//! Whether an output is to be driven in HDR10, decided with no GPU (`docs/design/color.md`, "Stage 4,
//! PR 2"). Nothing calls this yet: the output itself (the framebuffer, `use_hdr`) is the next piece.
//!
//! **It is asked for** (`SYSDECK_WM_HDR=1`, `color_policy::Mode`) and off by default: off, nothing here
//! wants HDR, every output keeps the formats it has today and none is described as driven in HDR.

pub mod state;

use smithay::backend::allocator::Fourcc;
use smithay::backend::drm::hdr::{Eotf, HdrCapabilities, HdrOutput};
use sysdeck_color::Display;

use crate::color_policy::{Mode, says_hdr10};

use state::State;

/// The peak assumed for a monitor that does not say its own, in cd/m²: the floor of the lowest
/// certified HDR tier (DisplayHDR 400), so that a screen that says nothing is never told it can show
/// more than the least HDR screen does.
const DEFAULT_PEAK: f32 = 400.0;
/// What a monitor may say of its peak is kept in this range, in cd/m²: 50 is the least that the EDID
/// can encode, 10 000 is the top of PQ.
const PEAK_RANGE: (f32, f32) = (50.0, 10_000.0);
/// The black assumed when the monitor does not say it, in cd/m².
const DEFAULT_BLACK: f32 = 0.0;
/// What a monitor may say of its black is kept in this range, in cd/m².
const BLACK_RANGE: (f32, f32) = (0.0, 1.0);

/// The framebuffer formats of an output that is tried or driven in HDR: ten bits of each color.
const HDR_FORMATS: [Fourcc; 2] = [Fourcc::Xrgb2101010, Fourcc::Argb2101010];
/// The ones of any other output, as they are today.
const SDR_FORMATS: [Fourcc; 2] = [Fourcc::Argb8888, Fourcc::Xrgb8888];

/// A value of the monitor kept in `range`; one that is not a number, or is missing, is `default`.
fn bounded(value: Option<f32>, range: (f32, f32), default: f32) -> f32 {
    value
        .filter(|value| value.is_finite())
        .map_or(default, |value| value.clamp(range.0, range.1))
}

/// The HDR10 that an output is to be driven in, if it is to be: the mode is on, its EDID says PQ **and**
/// BT.2020 (HLG alone is not enough: the renderer has nothing for it) and its connector reports HDR
/// capabilities (it has the properties) that take PQ. The peak and the black are the ones the monitor
/// says, kept to sane bounds.
pub fn wants_hdr(
    mode: Mode,
    display: Option<&Display>,
    capabilities: Option<&HdrCapabilities>,
) -> Option<HdrOutput> {
    let capabilities = capabilities.filter(|capabilities| capabilities.supports(Eotf::Pq))?;
    if mode == Mode::Off || !says_hdr10(display) {
        return None;
    }
    let peak = bounded(capabilities.max_luminance, PEAK_RANGE, DEFAULT_PEAK);
    let black = bounded(capabilities.min_luminance, BLACK_RANGE, DEFAULT_BLACK);
    Some(HdrOutput::hdr10(peak, black))
}

/// Whether an output in this state is driven in HDR: what `DRIVEN_IN_HDR` will be replaced by.
pub fn driven_in_hdr(state: State) -> bool {
    state == State::Hdr
}

/// The formats of the framebuffer of an output in this state: ten bits while HDR is tried or driven.
pub fn framebuffer_formats(state: State) -> [Fourcc; 2] {
    match state {
        State::Trying | State::Hdr => HDR_FORMATS,
        State::Sdr | State::Refused(_) => SDR_FORMATS,
    }
}

#[cfg(test)]
mod tests;
