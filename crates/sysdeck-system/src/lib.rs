//! The System panel: the name of the machine, its clock and time zone, its language and keyboard.
//!
//! `systemd-hostnamed`, `systemd-timedated` and `systemd-localed` decide, asking polkit
//! themselves, who may change them, so the panel talks to them directly from the unprivileged
//! TUI: there is no service of ours in between.

use sysdeck_panel::PanelView;

mod bus;
mod draw;
mod edit;
#[cfg(test)]
mod fake;
mod job;
mod model;
mod nixos;
mod panel;
#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "system";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::SystemPanel::new())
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
        assert_eq!(panel.icon(), "\u{f108}");
        assert_eq!(t!("title", locale = "en-US"), "System");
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
