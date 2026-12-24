//! The Bluetooth panel: the adapter and the devices around it, and what to do with them.
//!
//! BlueZ decides on its own, with its D-Bus policy, who may use it (in the usual policy
//! any local user), so the panel talks to it directly from the unprivileged TUI: there is
//! no service of ours in between and no polkit. Pairing a new device needs an agent of
//! ours that answers PIN and confirmation requests, and comes later.

use sysdeck_panel::PanelView;

mod agent;
mod bluez;
mod draw;
#[cfg(test)]
mod fake;
pub mod indicator;
mod job;
pub mod keys;
mod model;
mod network;
mod nixos;
mod panel;
mod parse;
mod prompt;
mod prompt_draw;
mod rfkill;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "bluetooth";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::BluetoothPanel::new())
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(panel.icon(), "\u{f293}");
        assert_eq!(t!("title", locale = "en-US"), "Bluetooth");
        assert!(!t!("title", locale = "es-ES").contains("title"));
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
