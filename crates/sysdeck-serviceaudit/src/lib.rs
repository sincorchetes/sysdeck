//! The security audit of services: how exposed each service of systemd is left, worked out from
//! the sandboxing properties of its unit (see `docs/design/services.md`).
//!
//! It is read only, from the unprivileged TUI, over D-Bus, and only when someone looks at it.

use sysdeck_panel::PanelView;

mod bus;
mod draw;
mod exceptions;
mod job;
mod panel;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "serviceaudit";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::ServiceAuditPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Service audit");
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
