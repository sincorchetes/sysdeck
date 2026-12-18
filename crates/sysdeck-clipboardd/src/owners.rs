//! Who may talk to `org.sysdeck.Clipboard1`: the programs of sysdeck where the user acts (the rule
//! is `sysdeck-owners`'s) and, of them, these.

use zbus::Connection;

/// The names of the executables that may ask: the TUI and the window, which hold the panel of the
/// module, the bar, which has the menu, and the search box.
pub const OWNERS: [&str; 4] = [
    "sysdeck",
    "sysdeck-window",
    "sysdeck-bar",
    "sysdeck-clipboard-search",
];

/// The daemon of the session bus, with the owners of the clipboard.
pub fn on_the_bus(connection: Connection) -> sysdeck_owners::OnTheBus {
    sysdeck_owners::OnTheBus::new(connection, &OWNERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owners_are_where_the_user_acts() {
        assert_eq!(
            OWNERS,
            [
                "sysdeck",
                "sysdeck-window",
                "sysdeck-bar",
                "sysdeck-clipboard-search"
            ]
        );
    }
}
