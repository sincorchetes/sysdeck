//! What the compositor says of color, decided with no GPU and no state (`docs/design/color.md`, "HDR in
//! the renderer"): the description of each output and what is announced as supported.
//!
//! **It is asked for** (`SYSDECK_WM_HDR=1`) and off by default. Off, everything here gives what the
//! compositor said before it existed: the description of a screen that its EDID makes, and only sRGB as
//! supported, so that a screen does not change by a pixel. On, an output that is **driven in HDR** and says
//! in its EDID that it takes PQ and BT.2020 is described as HDR10, and the sets of colors that the outputs
//! show are announced to the programs that draw for them.
//!
//! The half that draws (which surface is converted, and how) is the next piece, with the element that
//! uses it: this module decides what to say, not what to draw.

mod draw;

use std::ffi::OsStr;

use sysdeck_compositor::reexports::wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::{
    Primaries, TransferFunction,
};
use sysdeck_compositor::wayland::color_management::{ImageDescription, Supported};
use sysdeck_color::Display;

pub use draw::{Draw, draw, picture_description};

/// The variable that asks for it.
pub const ASKED_FOR: &str = "SYSDECK_WM_HDR";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Off,
    On,
}

impl Mode {
    /// `1` is on; anything else (no value, `0`, `true`, nothing at all) is off.
    pub fn from_env(value: Option<&OsStr>) -> Self {
        if value.is_some_and(|value| value == "1") {
            Self::On
        } else {
            Self::Off
        }
    }

    /// What the environment of this process says.
    pub fn current() -> Self {
        Self::from_env(std::env::var_os(ASKED_FOR).as_deref())
    }
}

/// What is known of an output: what its monitor says of itself, and whether it is **driven** in HDR (a
/// mode of the connector and a framebuffer that holds the range). Nothing drives an output in HDR yet,
/// so nothing is described as HDR10 however much the monitor says it could be.
#[derive(Debug, Clone, Copy)]
pub struct Panel<'a> {
    pub display: Option<&'a Display>,
    pub driven_in_hdr: bool,
}

/// Whether the monitor says that it takes PQ and BT.2020, which is what HDR10 is.
pub(crate) fn says_hdr10(display: Option<&Display>) -> bool {
    display.is_some_and(|display| display.bt2020 && display.hdr.is_some_and(|hdr| hdr.eotfs.pq))
}

/// The description of an output. `from_the_panel` is the one that its EDID makes (what was said before
/// this module); it stays unless the output is driven in HDR, the monitor says it takes HDR10 and the user
/// asked for it.
pub fn output_description(
    mode: Mode,
    panel: &Panel,
    from_the_panel: ImageDescription,
) -> ImageDescription {
    if mode == Mode::On && panel.driven_in_hdr && says_hdr10(panel.display) {
        ImageDescription::hdr10()
    } else {
        from_the_panel
    }
}

/// What is announced to the programs, from the descriptions of the outputs that are on. Off, or with no
/// output, it is sRGB. On, a set is announced only while an output shows it: Display P3 while one has the
/// primaries of Display P3 or of BT.2020 by name, and BT.2020 with PQ while one is described with PQ.
pub fn supported(mode: Mode, outputs: &[ImageDescription]) -> Supported {
    let mut supported = Supported::default();
    if mode == Mode::Off {
        return supported;
    }
    let wide = outputs.iter().any(|output| {
        matches!(
            output.named_primaries,
            Some(Primaries::DisplayP3 | Primaries::Bt2020)
        )
    });
    let pq = outputs
        .iter()
        .any(|output| output.transfer == TransferFunction::St2084Pq);
    if wide {
        supported.primaries.push(Primaries::DisplayP3);
    }
    if pq {
        supported.primaries.push(Primaries::Bt2020);
        supported.transfers.push(TransferFunction::St2084Pq);
    }
    supported
}

#[cfg(test)]
pub(crate) mod tests;
