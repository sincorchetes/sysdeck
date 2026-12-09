//! The audit log: what the privileged services of sysdeck wrote in the journal about each request
//! (who asked, what for, and whether it was done or refused; see `sysdeck-audit`).
//!
//! It is read only, from the unprivileged TUI, and only when someone looks at it or asks again.
//! The journal is read directly, the documented exception of the Logs panel.

use sysdeck_panel::PanelView;

mod draw;
mod job;
mod journal;
mod panel;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "auditlog";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::AuditLogPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Audit log");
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
