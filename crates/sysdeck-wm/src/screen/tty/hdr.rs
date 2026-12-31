//! Whether an output is to be driven in HDR10, decided with no GPU (`docs/design/color.md`, "Stage 4"),
//! and what is done to it (`apply`): a framebuffer of ten bits, the bits of the connector, and its
//! colorspace and metadata.
//!
//! **It is asked for** (`SYSDECK_WM_HDR=1`, `color_policy::Mode`) and off by default: off, nothing here
//! wants HDR, every output keeps the formats it has today and none is described as driven in HDR.

pub mod apply;
pub mod card;
pub mod report;
pub mod state;

use sysdeck_color::Display;
use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::drm::compositor::FrameFlags;
use sysdeck_compositor::backend::drm::hdr::{Eotf, HdrCapabilities, HdrOutput};

use crate::color_policy::{Mode, says_hdr10};

use state::State;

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
/// says, kept to sane bounds; a monitor that says no peak is sent none (`hdr10_for`).
pub fn wants_hdr(
    mode: Mode,
    display: Option<&Display>,
    capabilities: Option<&HdrCapabilities>,
) -> Option<HdrOutput> {
    let capabilities = capabilities.filter(|capabilities| capabilities.supports(Eotf::Pq))?;
    if mode == Mode::Off || !says_hdr10(display) {
        return None;
    }
    Some(hdr10_for(
        capabilities.max_luminance,
        capabilities.min_luminance,
    ))
}

/// The HDR10 metadata for what a monitor says of its light, in cd/m². With a peak, it is the peak and
/// the black kept to sane bounds. **With no peak** (the EDID has the block of HDR but not its
/// luminance, as some televisions do) or one that is not a number, **no luminance is sent at all**
/// (`HdrOutput::hdr10_unknown_light`: the four fields are `0`) and nothing is made up: a peak the
/// monitor never said is not sent as if it had (before, 400 was). What the monitor does with a `0` is
/// up to its firmware, and the CTA-861-G text that would say it is not at hand: it is to be seen on
/// the screen (`wm-checks.md`).
pub fn hdr10_for(peak: Option<f32>, black: Option<f32>) -> HdrOutput {
    let Some(peak) = peak.filter(|peak| peak.is_finite()) else {
        return HdrOutput::hdr10_unknown_light();
    };
    let peak = peak.clamp(PEAK_RANGE.0, PEAK_RANGE.1);
    HdrOutput::hdr10(peak, bounded(black, BLACK_RANGE, DEFAULT_BLACK))
}

/// Whether an output in this state is driven in HDR.
pub fn driven_in_hdr(state: State) -> bool {
    state == State::Hdr
}

/// Whether a frame that reaches the monitor shows that HDR works: the first one that is seen while the
/// output is in HDR.
pub fn frame_confirms_hdr(state: State, confirmed: bool) -> bool {
    confirmed || state == State::Hdr
}

/// Whether a commit that fails is the card refusing HDR: in HDR, and before any frame was seen in it,
/// the commit is the modeset. Later, or in any other state, the failure is not about HDR.
pub fn failure_is_the_modeset(state: State, confirmed: bool) -> bool {
    state == State::Hdr && !confirmed
}

/// Whether a framebuffer has ten bits for each color, which is what HDR10 needs.
pub fn ten_bit(format: Fourcc) -> bool {
    HDR_FORMATS.contains(&format)
}

/// The formats an output that is wanted in HDR is made with, tried in order: the ten bits first, and
/// the eight bits of today last, so that a card that has no ten bits still lights the monitor (in SDR)
/// and does not leave it black. The list of the manager is never widened.
pub fn creation_formats() -> Vec<Fourcc> {
    [State::Trying, State::Sdr]
        .into_iter()
        .flat_map(framebuffer_formats)
        .collect()
}

/// How a frame of an output in this state may reach the screen. **In HDR nothing is scanned out
/// directly** (decided with the user): a surface that goes straight to a plane skips the conversion to
/// PQ and would be shown as if its values were already PQ. The cursor plane is left too, for the same
/// reason, until the cursor is converted.
///
/// **Otherwise the primary plane takes a buffer of any format**, not only the one we draw into: every
/// output is made with ten bits first (`creation_formats`), so a program of eight bits (`XR24`,
/// `AR24`, nearly all of them) would never be shown with no drawing. Nothing is converted outside HDR,
/// so the colors are the same; a format the plane does not take fails the test commit, and the frame
/// is drawn as before.
pub fn frame_flags(state: State) -> FrameFlags {
    if driven_in_hdr(state) {
        FrameFlags::empty()
    } else {
        FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY
    }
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
