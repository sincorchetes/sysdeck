//! The Display panel: the monitors (under `sysdeck-wm`), and the brightness of screens and keyboard.
//!
//! The lights are read from `/sys` (read-only) and changed through `systemd-logind`
//! (`SetBrightness` of the session of the user), which is how a program without privileges is
//! allowed to: sysdeck writes nothing to `/sys` and there is no service of ours behind it.

use sysdeck_panel::PanelView;

mod bus;
mod color;
mod draw;
#[cfg(test)]
mod fake;
mod job;
pub mod keys;
mod model;
mod panel;
mod read;
mod screens;
#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "display";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::DisplayPanel::new())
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
        assert_eq!(panel.icon(), "\u{f185}");
        assert_eq!(t!("title", locale = "en-US"), "Display");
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
