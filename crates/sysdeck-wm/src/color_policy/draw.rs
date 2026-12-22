//! How a surface is drawn on an output, decided from the two descriptions and with no GPU.
//!
//! Colors are never made wrong to be made different: whatever is not sure to be right is drawn `AsIs`,
//! which is what the compositor always did and keeps the surface eligible for direct scanout.

use smithay::backend::renderer::colorspace::{ColorSpace, Conversion, Transfer};
use smithay::wayland::color_management::ImageDescription;

use super::Mode;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Draw {
    /// The pixels of the client go to the screen as they are.
    AsIs,
    /// They go through the shader of color with this conversion, so they are composed, never scanned out.
    Convert(Conversion),
}

/// How to draw a surface whose description is `surface` (`None`: the client said nothing) on an output
/// described as `output`.
///
/// `AsIs` when the mode is off, when the surface has no description, when the renderer cannot work with
/// either side, when both are the same color space, and when they differ only in the curve of an SDR
/// pair with the same primaries (sRGB against gamma 2.2: the white and the primaries are the same, and
/// the difference is the one that every program already has on a screen of gamma 2.2).
pub fn draw(mode: Mode, surface: Option<&ImageDescription>, output: &ImageDescription) -> Draw {
    if mode == Mode::Off {
        return Draw::AsIs;
    }
    let Some(surface) = surface else {
        return Draw::AsIs;
    };
    let (Some(from), Some(to)) = (surface.color_space(), output.color_space()) else {
        return Draw::AsIs;
    };
    if from == to || only_the_sdr_curve_differs(&from, &to) {
        return Draw::AsIs;
    }
    surface
        .conversion_to(output)
        .map_or(Draw::AsIs, Draw::Convert)
}

fn only_the_sdr_curve_differs(from: &ColorSpace, to: &ColorSpace) -> bool {
    let sdr_curve = |transfer| matches!(transfer, Transfer::Srgb | Transfer::Gamma22);
    from.primaries == to.primaries && sdr_curve(from.transfer) && sdr_curve(to.transfer)
}

#[cfg(test)]
mod tests;
