//! The Logs panel: the journal of systemd, without a command.
//!
//! The journal has no D-Bus API, so its files are read directly (see `journal`, a documented
//! exception): read-only, unprivileged, with a pure-Rust reader. What the panel shows is what the
//! system lets the user read. Everything in an entry is written by some program and is cleaned
//! of escape sequences and control characters before it is kept.

use sysdeck_panel::PanelView;

mod draw;
mod export;
mod job;
mod journal;
mod model;
mod panel;
mod picker;
mod range;
mod range_box;
#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "logs";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::LogsPanel::new())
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
        assert_eq!(panel.icon(), "\u{f0f6}");
        assert_eq!(t!("title", locale = "en-US"), "Logs");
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
