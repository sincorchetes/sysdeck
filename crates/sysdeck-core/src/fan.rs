//! Fans that the machine lets software control, and the rules for doing it safely.
//!
//! A fan that is set by hand and then forgotten can cook the machine, so what may be asked is
//! narrow and written here once, for the service that does it and the panel that asks: a
//! speed is a whole percent between [`MIN_PERCENT`] and 100 (a fan is never asked to stop), the
//! control is a **lease** that ends by itself ([`LEASE`]) so a program that dies leaves the fans
//! back under the chip's own control, and nothing is done while the machine is hot
//! ([`HOT`]). A fan is named by the chip it belongs to, never by a path.

pub mod curve;
pub mod sysfs;

use std::time::Duration;

/// The slowest a fan may be asked to go, in percent. Many fans stall below this.
pub const MIN_PERCENT: u8 = 25;
/// How long a manual speed lasts without being asked for again. The panel asks again while it
/// is open, so closing it (or crashing) gives the fans back to the chip.
pub const LEASE: Duration = Duration::from_secs(90);
/// Above this temperature, in degrees, no fan is held by hand and what was is given back.
pub const HOT: f64 = 85.0;
/// The longest id of a fan taken.
pub const MAX_ID: usize = 80;

/// What can be asked of a fan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// A speed, in percent of the most the fan does.
    Manual(u8),
    /// The chip decides again.
    Automatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Under [`MIN_PERCENT`], or over 100.
    OutOfRange,
    /// The machine is too hot to hold a fan by hand.
    TooHot,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refusal::OutOfRange => "a fan speed is between 25 and 100 percent",
            Refusal::TooHot => "the machine is too hot to hold a fan by hand",
        })
    }
}

/// Checks a request against the rules. `hottest` is the highest temperature known, if any.
pub fn check(control: Control, hottest: Option<f64>) -> Result<Control, Refusal> {
    if let Control::Manual(percent) = control {
        if !(MIN_PERCENT..=100).contains(&percent) {
            return Err(Refusal::OutOfRange);
        }
        if hottest.is_some_and(|t| t >= HOT) {
            return Err(Refusal::TooHot);
        }
    }
    Ok(control)
}

/// The value of `pwmN` for a speed in percent: 0 to 255.
pub fn pwm_of(percent: u8) -> u8 {
    let scaled = u32::from(percent.min(100))
        .saturating_mul(255)
        .saturating_add(50)
        / 100;
    u8::try_from(scaled).unwrap_or(u8::MAX)
}

/// The speed in percent of a value of `pwmN`.
pub fn percent_of(pwm: u8) -> u8 {
    let scaled = u32::from(pwm).saturating_mul(100).saturating_add(127) / 255;
    u8::try_from(scaled).unwrap_or(100)
}

/// Whether `id` can be the name of a fan: short, and letters, digits and `_.:-`.
pub fn is_fan_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
}

/// A fan the machine has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fan {
    pub id: String,
    pub chip: String,
    /// The folder of its chip in `class/hwmon` (`hwmon3`) and its number there, which is how the
    /// sensor of its speed (`hwmon3/fan1`) is told to be the same fan.
    pub hwmon: String,
    pub index: u32,
    /// What it does now, if the chip says.
    pub rpm: Option<u32>,
    /// What `pwmN_enable` says: 1 is by hand, anything above is the chip's.
    pub enable: Option<u32>,
    /// What `pwmN` says, in percent.
    pub percent: Option<u8>,
}

impl Fan {
    pub fn by_hand(&self) -> bool {
        self.enable == Some(1)
    }
}

#[cfg(test)]
mod tests;
