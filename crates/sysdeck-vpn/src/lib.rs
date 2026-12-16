//! The VPN panel: the VPNs saved in NetworkManager, whether each is connected, and what to
//! do with them.
//!
//! NetworkManager decides on its own, asking polkit, who may connect, disconnect, delete
//! or change a VPN, so the panel talks to it directly from the unprivileged TUI: there is
//! no service of ours in between. The VPN itself is up to the plugin of each one.

use sysdeck_panel::PanelView;

mod draw;
#[cfg(test)]
mod fake;
mod guided;
pub mod indicator;
mod job;
mod model;
mod nm;
mod options;
mod options_draw;
mod panel;
mod parse;
mod schema;
mod wgkey;
mod wireguard;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "vpn";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::VpnPanel::new())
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
        assert_eq!(panel.icon(), "\u{f023}");
        assert_eq!(t!("title", locale = "en-US"), "VPN");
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
