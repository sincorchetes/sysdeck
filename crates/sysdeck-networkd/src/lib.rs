//! The Networkd panel: the interfaces of `systemd-networkd`, which is what netplan drives on
//! most servers.
//!
//! Everything goes through `org.freedesktop.network1`, unprivileged; `networkd` asks polkit
//! itself for what changes something.

use sysdeck_panel::PanelView;

mod bus;
mod draw;
mod model;
mod netplan;
mod panel;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "networkd";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::NetworkdPanel::default())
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
        assert_eq!(panel.icon(), "\u{f233}");
        assert_eq!(t!("title", locale = "en-US"), "Networkd");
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
