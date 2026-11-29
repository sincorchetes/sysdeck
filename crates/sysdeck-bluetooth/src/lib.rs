//! The Bluetooth panel. Not implemented yet: it only shows its heading.

use rust_i18n::t;
use sysdeck_panel::{PanelView, Placeholder};

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "bluetooth";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(Placeholder::new(ID, || t!("title"), "\u{f293}"))
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(panel.icon(), "\u{f293}");
        assert_eq!(t!("title", locale = "en-US"), "Bluetooth");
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
