//! The WiFi panel: the radio, the interface and the networks around it.
//!
//! NetworkManager decides on its own, asking polkit, who may scan and who may switch the
//! radio, so the panel talks to it directly from the unprivileged TUI: there is no service
//! of ours in between.

use sysdeck_panel::PanelView;

mod draw;
mod eap;
#[cfg(test)]
mod fake;
mod hidden;
mod hidden_draw;
mod hotspot;
mod hotspot_draw;
mod job;
mod login;
mod login_draw;
mod model;
mod nm;
mod panel;
mod parse;
mod prompt;
mod prompt_draw;
mod settings;
mod settings_draw;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "wifi";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::WifiPanel::new())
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
        assert_eq!(panel.icon(), "\u{f1eb}");
        assert_eq!(t!("title", locale = "en-US"), "WiFi");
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
