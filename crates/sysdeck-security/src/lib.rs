//! The Security module: one entry of the module list with a tab for each topic (see
//! `docs/design/security.md`). Each tab is a panel of its own crate, behind a feature, so a
//! build can leave out the ones it does not want.

use rust_i18n::t;
use sysdeck_panel::{PanelView, Tabbed};

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "security";

pub fn panel() -> Box<dyn PanelView> {
    let tabs: Vec<Box<dyn PanelView>> = vec![
        #[cfg(feature = "serviceaudit")]
        sysdeck_serviceaudit::panel(),
        #[cfg(feature = "auditlog")]
        sysdeck_auditlog::panel(),
        #[cfg(feature = "auditevents")]
        sysdeck_auditevents::panel(),
        #[cfg(feature = "accesscontrol")]
        sysdeck_accesscontrol::panel(),
    ];
    Box::new(Tabbed::new(ID, || t!("title"), "\u{f21b}", tabs))
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_module_is_named_and_titled() {
        assert_eq!(panel().id(), ID);
        assert_eq!(t!("title", locale = "en-US"), "Security");
        assert!(!t!("title", locale = "es-ES").contains("title"));
    }

    #[cfg(feature = "serviceaudit")]
    #[test]
    fn the_module_owns_the_messages_of_its_tabs() {
        assert!(panel().owns(sysdeck_serviceaudit::ID));
    }

    #[cfg(feature = "auditlog")]
    #[test]
    fn the_module_owns_the_messages_of_the_audit_log_too() {
        assert!(panel().owns(sysdeck_auditlog::ID));
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
