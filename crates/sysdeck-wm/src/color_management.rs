//! What the compositor says of color to the programs (`wp_color_management_v1`): what each screen
//! shows, and what a program should draw for it. It says it and nothing more: no color is
//! transformed, so only what is shown right already is announced as supported (sRGB content), and
//! a program that asks for any other encoding is told it is not supported.
//!
//! The description of a screen comes from what the monitor says of itself (its EDID); one that
//! says nothing is taken for sRGB.

use std::sync::Mutex;

use smithay::output::Output;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::color_management::{
    Chromaticities, ColorManagementHandler, ColorManagementState, ImageDescription, Supported,
    named_chromaticities,
};
use sysdeck_color::Display;
use smithay::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    Primaries, TransferFunction,
};

use crate::state::State;

/// How far, in x and in y, the corners of a panel may be from a standard set to be called by its
/// name.
const NAMED_WITHIN: u32 = 15_000;

pub struct ColorManagement {
    pub(crate) state: ColorManagementState,
}

impl ColorManagement {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            state: ColorManagementState::new::<State>(display, Supported::default()),
        }
    }

    /// Sends the answers that programs asked for: after each dispatch of the clients.
    pub fn flush_information(&mut self) {
        self.state.flush_information();
    }
}

/// What a screen shows, kept with the screen.
struct ScreenColor(Mutex<ImageDescription>);

/// Remembers what the monitor of `output` says of its colors.
pub fn describe_screen(output: &Output, display: Option<&Display>) {
    let description = description_of(display);
    output
        .user_data()
        .insert_if_missing_threadsafe(|| ScreenColor(Mutex::new(description)));
}

fn description_of(display: Option<&Display>) -> ImageDescription {
    let Some(primaries) = display.and_then(|display| display.primaries) else {
        return ImageDescription::srgb();
    };
    let corner = |(x, y): (f32, f32)| [millionths(x), millionths(y)];
    let chromaticities = [
        corner(primaries.red),
        corner(primaries.green),
        corner(primaries.blue),
        corner(primaries.white),
    ];
    ImageDescription {
        chromaticities,
        named_primaries: name_of(&chromaticities),
        transfer: TransferFunction::Gamma22,
        ..ImageDescription::srgb()
    }
}

/// A coordinate of the diagram of colors in the unit of the protocol, within the diagram.
fn millionths(coordinate: f32) -> i32 {
    if !coordinate.is_finite() {
        return 0;
    }
    // The cast saturates, and the range is the diagram's.
    (coordinate.clamp(0.0, 1.0) * 1_000_000.0).round() as i32
}

/// The standard set the corners are those of, if any.
fn name_of(chromaticities: &Chromaticities) -> Option<Primaries> {
    [
        Primaries::Srgb,
        Primaries::DisplayP3,
        Primaries::AdobeRgb,
        Primaries::Bt2020,
    ]
    .into_iter()
    .find(|name| {
        named_chromaticities(*name).is_some_and(|known| {
            known
                .iter()
                .flatten()
                .zip(chromaticities.iter().flatten())
                .all(|(a, b)| a.abs_diff(*b) <= NAMED_WITHIN)
        })
    })
}

impl ColorManagementHandler for State {
    fn color_management_state(&mut self) -> &mut ColorManagementState {
        &mut self.compat.color.state
    }

    fn output_image_description(&mut self, output: &Output) -> ImageDescription {
        description_on(output)
    }

    fn preferred_image_description(&mut self, surface: &WlSurface) -> ImageDescription {
        let window = self.window_of(surface);
        let output = window
            .and_then(|window| self.output_of_window(window))
            .or_else(|| self.current_output());
        output.map_or_else(ImageDescription::srgb, description_on)
    }
}

fn description_on(output: &Output) -> ImageDescription {
    output
        .user_data()
        .get::<ScreenColor>()
        .and_then(|color| color.0.lock().ok().map(|description| *description))
        .unwrap_or_else(ImageDescription::srgb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysdeck_color::Primaries as Panel;

    fn display(red: (f32, f32), green: (f32, f32)) -> Display {
        Display {
            primaries: Some(Panel {
                red,
                green,
                blue: (0.15, 0.06),
                white: (0.3127, 0.3290),
            }),
            ..Display::default()
        }
    }

    #[test]
    fn a_monitor_that_says_nothing_is_srgb() {
        assert_eq!(description_of(None), ImageDescription::srgb());
        assert_eq!(
            description_of(Some(&Display::default())),
            ImageDescription::srgb()
        );
    }

    #[test]
    fn a_panel_of_the_srgb_corners_is_called_srgb() {
        let described = description_of(Some(&display((0.64, 0.33), (0.30, 0.60))));
        assert_eq!(described.named_primaries, Some(Primaries::Srgb));
    }

    #[test]
    fn a_wider_panel_keeps_its_own_corners_and_no_name() {
        let described = description_of(Some(&display((0.664, 0.325), (0.308, 0.628))));
        assert_eq!(described.named_primaries, None);
        assert_eq!(described.chromaticities[0], [664_000, 325_000]);
        assert_eq!(described.chromaticities[1], [308_000, 628_000]);
    }

    #[test]
    fn what_cannot_be_a_coordinate_is_clamped() {
        assert_eq!(millionths(f32::NAN), 0);
        assert_eq!(millionths(f32::INFINITY), 0);
        assert_eq!(millionths(-3.0), 0);
        assert_eq!(millionths(7.0), 1_000_000);
    }
}
