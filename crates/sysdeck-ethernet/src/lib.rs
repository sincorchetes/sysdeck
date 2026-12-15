//! The Ethernet panel: the wired interfaces, how each is set up, and what to do with them.
//!
//! NetworkManager decides on its own, asking polkit, who may connect or disconnect an
//! interface, so the panel talks to it directly from the unprivileged TUI: there is no
//! service of ours in between.

use sysdeck_panel::PanelView;

mod bond;
mod bond_form;
mod bond_form_draw;
mod draw;
#[cfg(test)]
mod fake;
pub mod indicator;
mod job;
mod model;
mod nm;
mod panel;
mod parse;
mod settings;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "ethernet";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::EthernetPanel::new())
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
        assert_eq!(panel.icon(), "\u{f6ff}");
        assert_eq!(t!("title", locale = "en-US"), "Ethernet");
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
