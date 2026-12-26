//! How a surface is drawn on an output, decided from the two descriptions and with no GPU.
//!
//! Colors are never made wrong to be made different: whatever is not sure to be right is drawn `AsIs`,
//! which is what the compositor always did and keeps the surface eligible for direct scanout.

use sysdeck_compositor::backend::renderer::colorspace::{ColorSpace, Conversion, Transfer};
use sysdeck_compositor::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    Primaries, TransferFunction,
};
use sysdeck_compositor::wayland::color_management::ImageDescription;

use super::Mode;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Draw {
    /// The pixels of the client go to the screen as they are.
    AsIs,
    /// They go through the shader of color with this conversion, so they are composed, never scanned out.
    Convert(Conversion),
}

/// What a surface that says nothing is taken to be: the primaries of sRGB with the curve of a screen of
/// gamma 2.2, which is what the programs that know nothing of color are made for.
fn undescribed() -> ImageDescription {
    ImageDescription::named(Primaries::Srgb, TransferFunction::Gamma22)
}

fn is_hdr(output: &ImageDescription) -> bool {
    output
        .color_space()
        .is_some_and(|space| space.transfer == Transfer::Pq)
}

/// How to draw a surface whose description is `surface` (`None`: the client said nothing) on an output
/// described as `output`.
///
/// `AsIs` when the mode is off, when the surface has no description and the output is not HDR (there
/// it is shown as it always was), when the renderer cannot work with either side, when both are the
/// same color space, and when they differ only in the curve of an SDR pair with the same primaries
/// (sRGB against gamma 2.2: the white and the primaries are the same, and the difference is the one
/// that every program already has on a screen of gamma 2.2). On an HDR output a surface that says
/// nothing is taken for `undescribed`: its values would otherwise be read as PQ.
pub fn draw(mode: Mode, surface: Option<&ImageDescription>, output: &ImageDescription) -> Draw {
    if mode == Mode::Off {
        return Draw::AsIs;
    }
    let assumed;
    let surface = match surface {
        Some(surface) => surface,
        None if is_hdr(output) => {
            assumed = undescribed();
            &assumed
        }
        None => return Draw::AsIs,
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

/// What a picture of an output (a screenshot, a recording, a shared screen) is made for: the output's
/// own description, except on an HDR output, where it is sRGB. A program that takes a picture reads sRGB
/// unless it says otherwise, and PQ codes in eight bits would look washed out and say nothing of what
/// they are (`docs/design/color.md`, "The client side").
pub fn picture_description(output: &ImageDescription) -> ImageDescription {
    if is_hdr(output) {
        ImageDescription::srgb()
    } else {
        *output
    }
}

fn only_the_sdr_curve_differs(from: &ColorSpace, to: &ColorSpace) -> bool {
    let sdr_curve = |transfer| matches!(transfer, Transfer::Srgb | Transfer::Gamma22);
    from.primaries == to.primaries && sdr_curve(from.transfer) && sdr_curve(to.transfer)
}

#[cfg(test)]
mod tests;
