//! What `sysdeck-wm` and sysdeck tell each other about the monitors, with no socket between
//! them: the compositor writes the monitors it sees, sysdeck writes what the user wants of them,
//! and each reads the other's file. What is read is bounded and what makes no sense is left out.

pub mod capture;
pub mod dim;
mod files;
pub mod focus;
pub mod hdr;
mod modes;
mod number;
mod place;
mod projection;
pub mod record;
mod scale;
mod text;
mod update;
mod watch;

#[cfg(test)]
mod testing;

pub use files::{Folders, read, write};
pub use modes::pick;
pub use place::{MIRROR_AT, Placed, is_built_in, mirrors, place};
pub use projection::Projection;
pub use scale::{SCALES, automatic, step};
pub use text::{parse, render};
pub use update::update;
pub use watch::Watch;

/// The turns a monitor can be given, in degrees counter-clockwise as `wl_output` counts them.
pub const ROTATIONS: [u16; 4] = [0, 90, 180, 270];
/// The most monitors kept.
pub const MAX_MONITORS: usize = 16;
/// The most modes kept of one monitor.
pub const MAX_MODES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    /// In thousandths of a hertz.
    pub refresh: u32,
}

/// Where a monitor goes, seen from the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
    /// A mirror: it shows what the first one shows, scaled to fit.
    Same,
}

impl Side {
    pub const ALL: [Self; 5] = [
        Self::Left,
        Self::Right,
        Self::Above,
        Self::Below,
        Self::Same,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Above => "above",
            Self::Below => "below",
            Self::Same => "same",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|side| side.name() == name)
    }
}

/// What the user wants of a monitor. `None` leaves it to the compositor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wish {
    pub on: bool,
    /// The size in pixels: the one the monitor prefers if not said.
    pub size: Option<(u16, u16)>,
    /// In thousandths of a hertz: the highest of that size if not said.
    pub rate: Option<u32>,
    pub side: Option<Side>,
    /// A percentage, one of [`SCALES`].
    pub scale: Option<u16>,
    /// A turn in degrees, one of [`ROTATIONS`]: none if not said.
    pub rotation: Option<u16>,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            on: true,
            size: None,
            rate: None,
            side: None,
            scale: None,
            rotation: None,
        }
    }
}

/// One monitor in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The connector, such as `HDMI-A-1`.
    pub name: String,
    pub wish: Wish,
    /// The mode in use; only the compositor says it.
    pub now: Option<Mode>,
    /// The scale in use; only the compositor says it.
    pub now_scale: Option<u16>,
    /// The modes offered; only the compositor says them.
    pub modes: Vec<Mode>,
}

impl Entry {
    pub fn wanted(name: &str, wish: Wish) -> Self {
        Self {
            name: name.to_owned(),
            wish,
            now: None,
            now_scale: None,
            modes: Vec::new(),
        }
    }
}

/// What is wanted of a monitor, among some entries.
pub fn wish_of(entries: &[Entry], name: &str) -> Wish {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.wish)
        .unwrap_or_default()
}

/// The entries with this one in the place of any of its name.
pub fn with(mut entries: Vec<Entry>, one: Entry) -> Vec<Entry> {
    entries.retain(|entry| entry.name != one.name);
    // The oldest goes if there is no room.
    let excess = entries.len().saturating_sub(MAX_MONITORS.saturating_sub(1));
    entries.drain(..excess);
    entries.push(one);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn off(name: &str) -> Entry {
        Entry::wanted(
            name,
            Wish {
                on: false,
                ..Wish::default()
            },
        )
    }

    #[test]
    fn a_monitor_nobody_spoke_of_is_on_and_left_to_the_compositor() {
        let entries = [off("DP-1")];
        assert!(!wish_of(&entries, "DP-1").on);
        assert_eq!(wish_of(&entries, "eDP-1"), Wish::default());
        assert!(Wish::default().on);
    }

    #[test]
    fn one_entry_is_replaced_and_there_are_never_too_many() {
        let on = Entry::wanted("DP-1", Wish::default());
        assert_eq!(with(vec![off("DP-1")], on.clone()), [on]);
        let full: Vec<Entry> = (0..MAX_MONITORS).map(|n| off(&format!("D-{n}"))).collect();
        let after = with(full, off("new"));
        assert_eq!(after.len(), MAX_MONITORS);
        assert_eq!(after.first().map(|e| e.name.as_str()), Some("D-1"));
        assert_eq!(after.last().map(|e| e.name.as_str()), Some("new"));
    }

    #[test]
    fn the_sides_are_found_by_their_names() {
        assert!(
            Side::ALL
                .into_iter()
                .all(|s| Side::named(s.name()) == Some(s))
        );
        assert_eq!(Side::named("behind"), None);
    }
}
