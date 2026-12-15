//! The Power panel: the power profile of the machine, and what it is powered by.
//!
//! `power-profiles-daemon` decides, asking polkit itself, who may change the profile, and
//! UPower says where the power comes from, so the panel talks to both from the unprivileged
//! TUI: there is no service of ours in between.

use sysdeck_panel::PanelView;

mod auto;
mod charge;
mod choice;
mod draw;
#[cfg(test)]
mod fake;
pub mod indicator;
mod job;
mod logind_form;
mod model;
mod nixos;
mod panel;
mod parse;
mod power;
mod profiles;
mod savings;
mod scheduler;
mod session_form;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "power";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::PowerPanel::new())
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
        assert_eq!(panel.icon(), "\u{f0e7}");
        assert_eq!(t!("title", locale = "en-US"), "Power");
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
