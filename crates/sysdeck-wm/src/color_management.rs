//! What the compositor says of color to the programs (`wp_color_management_v1`): what each screen
//! shows, and what a program should draw for it. It says it and nothing more: no color is
//! transformed, so only what is shown right already is announced as supported (sRGB content), and
//! a program that asks for any other encoding is told it is not supported.
//!
//! The description of a screen comes from what the monitor says of itself (its EDID); one that
//! says nothing is taken for sRGB.

use std::sync::Mutex;

use sysdeck_compositor::output::Output;
use sysdeck_compositor::wayland::color_management::ColorSurfaceCachedState;
use sysdeck_compositor::wayland::compositor::with_states;
use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::wayland::color_management::{
    Chromaticities, ColorManagementHandler, ColorManagementState, ImageDescription, Supported,
    named_chromaticities,
};
use sysdeck_color::Display;
use sysdeck_compositor::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    Primaries, TransferFunction,
};

use crate::color_policy::{
    Draw, Mode, Panel, draw, output_description, picture_description, supported,
};
use crate::state::State;

/// How far, in x and in y, the corners of a panel may be from a standard set to be called by its
/// name.
const NAMED_WITHIN: u32 = 15_000;

pub struct ColorManagement {
    pub(crate) state: ColorManagementState,
    /// What the environment said when the compositor began (`color_policy`).
    pub(crate) mode: Mode,
}

impl ColorManagement {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            state: ColorManagementState::new::<State>(display, Supported::default()),
            mode: Mode::current(),
        }
    }

    /// Announces what the screens that are on show (`color_policy::supported`), if that is not what was
    /// announced.
    pub fn refresh_support(&mut self, mode: Mode, outputs: &[ImageDescription]) {
        let wanted = supported(mode, outputs);
        if *self.state.supported() != wanted {
            self.state.set_supported(wanted);
        }
    }

    /// Sends the answers that programs asked for: after each dispatch of the clients.
    pub fn flush_information(&mut self) {
        self.state.flush_information();
    }
}

/// What a screen shows, kept with the screen.
struct ScreenColor(Mutex<ImageDescription>);

/// Remembers what the monitor of `output` says of its colors, for an output that is not driven in HDR
/// (yet: `describe_driven` says when it is).
pub fn describe_screen(output: &Output, display: Option<&Display>) {
    describe_driven(output, display, false);
}

/// Describes `output` as it is now: `driven` is whether it is driven in HDR, which makes it HDR10 if the
/// monitor says it takes it and HDR was asked for. It is told again each time that changes.
pub fn describe_driven(output: &Output, display: Option<&Display>, driven: bool) {
    describe_screen_for(output, display, Mode::current(), driven);
}

/// The same for a `mode` that is told, so that the two of them can be tried.
fn describe_screen_for(output: &Output, display: Option<&Display>, mode: Mode, driven: bool) {
    let panel = Panel {
        display,
        driven_in_hdr: driven,
    };
    let description = output_description(mode, &panel, description_of(display));
    let color = output
        .user_data()
        .get_or_insert_threadsafe(|| ScreenColor(Mutex::new(description)));
    if let Ok(mut current) = color.0.lock() {
        *current = description;
    }
}

impl State {
    /// What the screens that are on show, announced to the programs: after a screen comes or goes.
    pub fn refresh_color_support(&mut self) {
        self.refresh_color_support_for(Mode::current());
    }

    fn refresh_color_support_for(&mut self, mode: Mode) {
        let outputs: Vec<ImageDescription> = self.space.outputs().map(description_on).collect();
        self.compat.color.refresh_support(mode, &outputs);
    }
}

/// How a surface is drawn on `output` (`color_policy::draw`). The description of a surface is the one of
/// its root: what a subsurface says of itself is not looked at yet.
pub fn draw_on(
    color: &ColorManagement,
    surface: &WlSurface,
    output: &Output,
    target: Target,
) -> Draw {
    draw_when(color.mode, || described(surface), || target.of(output))
}

/// How what says nothing of its color is drawn on `output`: the surfaces that never described
/// themselves, the pictures and the solid colors of the compositor itself.
pub fn undescribed_on(color: &ColorManagement, output: &Output, target: Target) -> Draw {
    draw_when(color.mode, || None, || target.of(output))
}

/// What a frame of an output is drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The screen itself: what its monitor is shown.
    Screen,
    /// A picture of it for a program (`picture_description`): sRGB on an HDR screen.
    Picture,
}

impl Target {
    fn of(self, output: &Output) -> ImageDescription {
        match self {
            Self::Screen => description_on(output),
            Self::Picture => picture_description(&description_on(output)),
        }
    }
}

/// The same, with the two descriptions read only if the mode is on: off, nothing is looked at.
fn draw_when(
    mode: Mode,
    surface: impl FnOnce() -> Option<ImageDescription>,
    output: impl FnOnce() -> ImageDescription,
) -> Draw {
    if mode == Mode::Off {
        return Draw::AsIs;
    }
    draw(mode, surface().as_ref(), &output())
}

fn described(surface: &WlSurface) -> Option<ImageDescription> {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<ColorSurfaceCachedState>();
        cached.current().description().copied()
    })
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
mod tests;
#[cfg(test)]
mod wiring_tests;
