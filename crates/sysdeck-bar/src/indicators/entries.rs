//! The entries the menus of the indicators are made of.

use sysdeck_tray::{Entry, Kind};

/// The longest name of a thing (an output, a network) a menu shows.
pub const LONGEST_NAME: usize = 48;

/// An entry that does something when it is chosen.
pub fn entry(id: i32, label: String) -> Entry {
    Entry {
        id,
        label,
        kind: Kind::Normal,
        enabled: true,
        toggle: None,
        shortcut: String::new(),
        icon: None,
        children: Vec::new(),
        lazy: false,
    }
}

pub fn separator() -> Entry {
    Entry {
        kind: Kind::Separator,
        ..entry(0, String::new())
    }
}

/// A menu with these entries.
pub fn root_of(children: Vec<Entry>) -> Entry {
    Entry {
        children,
        ..entry(0, String::new())
    }
}

/// What a device or a network calls itself, which is not ours: without control characters, nor
/// what changes how a line is drawn without being seen (finding A-53), and at most
/// [`LONGEST_NAME`] characters.
pub fn short(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control() && !sysdeck_core::shown::is_hidden(*c))
        .take(LONGEST_NAME)
        .collect()
}
