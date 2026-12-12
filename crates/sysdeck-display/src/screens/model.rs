//! A monitor as a compositor tells it, and what can be asked of it.

use sysdeck_monitors::Side;

/// The scales offered; the one in use is offered too.
pub const SCALES: [f64; 9] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    /// In thousandths of a hertz, as niri counts it.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transform {
    #[default]
    Normal,
    Quarter,
    Half,
    ThreeQuarters,
    Flipped,
    FlippedQuarter,
    FlippedHalf,
    FlippedThreeQuarters,
}

impl Transform {
    pub const ALL: [Self; 8] = [
        Self::Normal,
        Self::Quarter,
        Self::Half,
        Self::ThreeQuarters,
        Self::Flipped,
        Self::FlippedQuarter,
        Self::FlippedHalf,
        Self::FlippedThreeQuarters,
    ];

    /// The name on niri's socket.
    pub fn wire(self) -> &'static str {
        [
            "Normal",
            "90",
            "180",
            "270",
            "Flipped",
            "Flipped90",
            "Flipped180",
            "Flipped270",
        ][self as usize]
    }

    /// The name in a configuration file.
    pub fn config(self) -> &'static str {
        [
            "normal",
            "90",
            "180",
            "270",
            "flipped",
            "flipped-90",
            "flipped-180",
            "flipped-270",
        ][self as usize]
    }

    pub fn from_wire(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|t| t.wire() == name)
            .unwrap_or_default()
    }
}

/// What is asked of a monitor. `None` leaves it to the compositor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub on: bool,
    /// niri takes one mode, with its rate; `sysdeck-wm` a size and a rate apart.
    pub mode: Option<Mode>,
    pub size: Option<(u16, u16)>,
    /// In thousandths of a hertz.
    pub rate: Option<u32>,
    pub scale: Option<f64>,
    /// Only niri takes a rotation and a position.
    pub transform: Transform,
    pub position: Option<(i32, i32)>,
    /// Only `sysdeck-wm` takes a side.
    pub side: Option<Side>,
}

/// Which compositor, and so what can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Niri,
    SysdeckWm,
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
    pub kind: Kind,
    /// The connector, such as `DP-1`.
    pub name: String,
    /// Maker and model, cleaned.
    pub label: String,
    pub modes: Vec<Mode>,
    /// The mode and the scale in use.
    pub current: Option<Mode>,
    pub current_scale: Option<f64>,
    pub now: Settings,
}

/// Whether turning `name` off would leave nothing to see.
pub fn is_the_last_one_on(screens: &[Screen], name: &str) -> bool {
    !screens.iter().any(|s| s.name != name && s.now.on)
}
