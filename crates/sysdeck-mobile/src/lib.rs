//! The Mobile panel: the modems with a SIM, their signal and operator, and the profiles
//! that say how to connect them.
//!
//! NetworkManager and ModemManager decide on their own, asking polkit, who may connect an
//! interface or unlock a SIM, so the panel talks to them directly from the unprivileged
//! TUI: there is no service of ours in between.

use sysdeck_panel::PanelView;

mod draw;
#[cfg(test)]
mod fake;
mod job;
mod model;
mod nm;
mod panel;
mod parse;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "mobile";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::MobilePanel::new())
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
        assert_eq!(panel.icon(), "\u{f012}");
        assert_eq!(t!("title", locale = "en-US"), "Mobile");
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
