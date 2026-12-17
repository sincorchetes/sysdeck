//! The Keyring panel: the passwords, other secrets and one-time codes of the user, kept by
//! `sysdeck-keyringd` in an encrypted vault. The panel is a client of that service on the session
//! bus and never has the key: secrets go in and out in pipes. See `docs/design/keyring.md`.

use sysdeck_panel::PanelView;

mod client;
mod draw;
mod export;
mod import;
mod job;
mod model;
mod panel;
mod secret;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "keyring";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::KeyringPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Keyring");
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
