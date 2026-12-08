//! The Kernel panel: sysctl profiles, the ones that come with sysdeck and the user's own.
//!
//! The settings are read from `/proc/sys`, unprivileged. Applying a profile has
//! `sysdeck-sysctld` write the one `sysctl.d` file of sysdeck and has systemd restart
//! `systemd-sysctl.service`, which is what applies it.

use sysdeck_panel::PanelView;

mod draw;
mod job;
mod machine;
mod nixos;
mod panel;
mod shortcuts;
mod store;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "sysctl";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::SysctlPanel::new())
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
        assert_eq!(panel.icon(), "\u{f1de}");
        assert_eq!(t!("title", locale = "en-US"), "Kernel");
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
