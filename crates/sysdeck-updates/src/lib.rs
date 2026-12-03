//! The Updates panel: what the package manager has to update, with what each update is about, and
//! the means to install some of it.
//!
//! It is a client of PackageKit (`sysdeck-packagekit`), the package manager's own D-Bus service:
//! PackageKit asks polkit by itself, so there is no service of ours in between. Reading asks for
//! no password; a change is first **simulated** (so the user sees what would be installed or
//! removed, and whether a restart is needed), then asked for a yes, and only then made, from that
//! key press, which is what lets polkit ask for a password. On a declarative system (NixOS) the
//! updates are decided in the configuration, so the panel lists them and says so.

use sysdeck_panel::PanelView;

mod draw;
mod job;
mod model;
mod panel;
mod source;
#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "updates";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::UpdatesPanel::new())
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
        assert_eq!(panel.icon(), "\u{f019}");
        assert_eq!(t!("title", locale = "en-US"), "Updates");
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
