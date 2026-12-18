//! The panel of the clipboard history: the entries, newest first, and what can be done with
//! them (put one back, delete it, clear them all, pause). It asks `sysdeck-clipboardd` for each
//! of them (`sysdeck_core::clipboard`): the content never comes over the bus, only the label.
//! The settings of the history are in the Settings panel.

use sysdeck_core::{clipboard_settings::ClipboardSettings, config::Store};
use sysdeck_panel::PanelView;

mod client;
mod draw;
mod job;
mod panel;

pub use client::{Act, Snapshot};

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "clipboard";

pub fn panel() -> Box<dyn PanelView> {
    let chosen = Store::of_user().map_or_else(ClipboardSettings::default, |store| {
        store.load().config.clipboard
    });
    Box::new(panel::ClipboardPanel::new(chosen))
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
        assert_eq!(panel.icon(), "\u{f328}");
        assert_eq!(t!("title", locale = "en-US"), "Clipboard");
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
