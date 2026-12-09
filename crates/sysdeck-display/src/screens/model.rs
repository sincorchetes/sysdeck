//! A monitor as niri tells it, and what can be asked of it.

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

/// What is asked of a monitor. `None` leaves it to niri.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub mode: Option<Mode>,
    pub scale: Option<f64>,
    pub transform: Transform,
    pub position: Option<(i32, i32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// The connector, such as `DP-1`.
    pub name: String,
    /// Maker and model, cleaned.
    pub label: String,
    pub modes: Vec<Mode>,
    pub now: Settings,
}

/// Whether turning `name` off would leave nothing to see.
pub fn is_the_last_one_on(screens: &[Screen], name: &str) -> bool {
    !screens.iter().any(|s| s.name != name && s.now.on)
}
