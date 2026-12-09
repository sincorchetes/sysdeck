//! The access control of the machine (SELinux or AppArmor): which one runs, what is known about it
//! without being root, and what it recently refused.
//!
//! It is read only and unprivileged, and only when someone looks at it or asks again. The facts come
//! from `sysdeck_core::security::mac` (an exception recorded there), the refusals from the journal
//! (the exception of the Logs panel). See `docs/design/security.md`.

use sysdeck_panel::PanelView;

mod booleans;
mod booleans_draw;
mod draw;
mod event;
mod job;
mod journal;
mod panel;
mod switch;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "accesscontrol";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::AccessControlPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Access control");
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
