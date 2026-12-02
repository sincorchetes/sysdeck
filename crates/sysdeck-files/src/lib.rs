//! The Files panel: a read-only browser of the file system, in columns (the folder above,
//! this one and a preview of what is under the cursor), in the way of terminal file
//! managers.
//!
//! It reads the disk as the user of the TUI, with `std::fs` and nothing else: that is the
//! documented exception to "everything goes through D-Bus", see `crate::fs`.

use sysdeck_panel::PanelView;

mod draw;
#[cfg(test)]
mod fake;
mod fs;
mod job;
mod model;
mod ops;
mod panel;
mod preview;
#[cfg(test)]
mod scratch;
mod send;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "files";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::FilesPanel::new())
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
        assert_eq!(panel.icon(), "\u{f07b}");
        assert_eq!(t!("title", locale = "en-US"), "Files");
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
