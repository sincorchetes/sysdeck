//! The power limit of a graphics card, and the rules for changing it.
//!
//! Some drivers (amdgpu) let software lower the power a card may draw, between a least and a
//! most that the chip itself gives, and go back to its default. Lowering it only slows the card
//! down, and the kernel forgets it at reboot, so there is no lease here as there is for fans: but
//! what may be asked is still narrow and written once, for the service that does it and the panel
//! that asks. A card is named by its place on the PCI bus, never by a path, and a limit is a
//! whole number of watts inside what that chip says it supports.

pub mod sysfs;

/// Whether `id` is the address of a card on the PCI bus: `dddd:bb:ss.f`.
pub fn is_card_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 12
        && bytes.get(4) == Some(&b':')
        && bytes.get(7) == Some(&b':')
        && bytes.get(10) == Some(&b'.')
        && id
            .chars()
            .enumerate()
            .all(|(i, c)| matches!(i, 4 | 7 | 10) || c.is_ascii_hexdigit())
}

/// A card whose power limit software may change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Its place on the PCI bus: `0000:03:00.0`.
    pub id: String,
    /// The folder of its chip in `class/hwmon` (`hwmon7`), which is how the sensor of its power
    /// (`hwmon7/power1`) is told to belong to it.
    pub hwmon: String,
    /// What the limit is now, the least and most the chip supports, and its default, in watts.
    pub current: Option<u32>,
    pub min: u32,
    pub max: u32,
    pub default: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Under what the chip supports, or over it.
    OutOfRange { min: u32, max: u32 },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Refusal::OutOfRange { min, max } = self;
        write!(f, "this card takes a limit from {min} to {max} watts")
    }
}

/// Checks a limit against what the chip supports.
pub fn check(card: &Card, watts: u32) -> Result<u32, Refusal> {
    if (card.min..=card.max).contains(&watts) {
        Ok(watts)
    } else {
        Err(Refusal::OutOfRange {
            min: card.min,
            max: card.max,
        })
    }
}

/// Microwatts, which is what the files hold, for a number of watts.
pub fn microwatts(watts: u32) -> u64 {
    u64::from(watts) * 1_000_000
}

#[cfg(test)]
mod tests;
