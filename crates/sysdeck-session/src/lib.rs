//! The Session panel: lock the screen, log out, suspend, hibernate, reboot and power off. It is
//! the module of the module list, and also what `sysdeck --power` shows alone, in the small
//! window that `sysdeck-wm` opens with its key.
//!
//! Logind is talked to directly from the unprivileged TUI: it asks polkit itself, and there is
//! no service of ours in between. What closes programs or turns the machine off asks first.

use sysdeck_panel::PanelView;

mod bus;
mod draw;
mod job;
mod model;
mod panel;
#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "session";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::SessionPanel::new(bus::System::default()))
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
        assert_eq!(panel.icon(), "\u{f011}");
        assert_eq!(t!("title", locale = "en-US"), "Session");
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
