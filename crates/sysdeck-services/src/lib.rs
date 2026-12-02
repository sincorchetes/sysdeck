//! The Services panel: the services and timers of systemd, to start, stop, restart, enable,
//! disable and mask them.
//!
//! Everything goes through systemd over D-Bus, from the unprivileged TUI: systemd asks polkit by
//! itself, so there is no service of ours in between. Where the unit files are read-only (NixOS)
//! enabling and disabling are refused by systemd, and the panel says where they are decided.

use sysdeck_panel::PanelView;

mod bus;
mod check;
mod draw;
mod files;
mod job;
mod model;
mod panel;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "services";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::ServicesPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Services");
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
