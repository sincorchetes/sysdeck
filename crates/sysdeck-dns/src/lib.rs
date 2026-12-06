//! The DNS panel: how the machine resolves names. What `systemd-resolved` is doing, which servers
//! and search domains each interface has, how the cache is doing, and a lookup of a name or an
//! address through it, as the programs of the machine would get it.
//!
//! `systemd-resolved` is talked to directly from the unprivileged TUI over D-Bus: it asks polkit
//! itself when something is changed, and there is no service of ours in between. The servers of an
//! interface are chosen where the network is managed (NetworkManager, in the network panels), not
//! here.

use sysdeck_panel::PanelView;

mod bus;
mod draw;
#[cfg(test)]
mod fake;
mod job;
mod links;
mod model;
mod nixos;
mod panel;
mod query;
#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "dns";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::DnsPanel::new())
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
        assert_eq!(panel.icon(), "\u{f0ac}");
        assert_eq!(t!("title", locale = "en-US"), "DNS");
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
