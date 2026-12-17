//! The SSH keys panel: the keys of `~/.ssh` (type, fingerprint, comment, whether the
//! private half has a passphrase, whether the agent holds it), making new ones, copying the
//! public half, changing a comment or a passphrase, and deleting.
//!
//! It works on the files of the user, as the user, with `std::fs` and `ssh-key`: the
//! documented exception is in `docs/design/sshkeys.md`.

use sysdeck_panel::PanelView;

mod agent;
mod draw;
mod job;
mod kex;
mod model;
mod panel;
mod secret;
mod store;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "sshkeys";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::SshKeysPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "SSH keys");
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
