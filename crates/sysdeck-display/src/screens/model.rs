//! A monitor as the compositor tells it, and what can be asked of it.

use sysdeck_monitors::Side;
use sysdeck_monitors::hdr::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    /// In thousandths of a hertz.
    pub refresh: u32,
}

impl Mode {
    pub fn hertz(self) -> f64 {
        f64::from(self.refresh) / 1000.0
    }

    pub fn label(self) -> String {
        format!("{}x{} @ {:.3} Hz", self.width, self.height, self.hertz())
    }
}

/// What is asked of a monitor. `None` leaves it to the compositor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub size: Option<(u16, u16)>,
    /// In thousandths of a hertz.
    pub rate: Option<u32>,
    pub scale: Option<f64>,
    pub side: Option<Side>,
    /// A turn in degrees, one of `sysdeck_monitors::ROTATIONS`.
    pub rotation: Option<u16>,
}

/// What can be done with the monitors, so tests need no compositor.
pub trait Compositor: Send + Sync + 'static {
    fn screens(&self) -> Result<Vec<Screen>, String>;
    fn apply(&self, name: &str, settings: &Settings) -> Result<(), String>;
    /// Saves a change that was confirmed.
    fn keep(&self, name: &str, settings: &Settings) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// The connector, such as `DP-1`.
    pub name: String,
    /// Built into the computer, or external.
    pub label: String,
    pub modes: Vec<Mode>,
    /// The mode and the scale in use.
    pub current: Option<Mode>,
    pub current_scale: Option<f64>,
    pub now: Settings,
    /// How the compositor drives it with regard to HDR; none if HDR was not asked for, or it did
    /// not say (`sysdeck_monitors::hdr`).
    pub hdr: Option<Status>,
}

/// Whether turning `name` off would leave nothing to see.
pub fn is_the_last_one_on(screens: &[Screen], name: &str) -> bool {
    !screens.iter().any(|s| s.name != name && s.now.on)
}
