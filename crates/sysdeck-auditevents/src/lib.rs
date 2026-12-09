//! The audit events of the kernel: who logged in, who used `sudo`, what failed to authenticate, which
//! services started, and whatever the audit rules of the machine record.
//!
//! They are read from the journal, which collects them from the kernel (`_TRANSPORT=audit`) whether or
//! not `auditd` runs, so nothing needs root and `/var/log/audit` is never opened. It is read only,
//! and only when someone looks at it or asks again. The refusals of SELinux and AppArmor are the
//! business of the Access control tab. See `docs/design/security.md`.

use sysdeck_panel::PanelView;

mod draw;
mod job;
mod journal;
mod panel;
mod record;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "auditevents";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::AuditEventsPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Audit events");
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
