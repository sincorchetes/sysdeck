//! The Sysinfo panel: what the machine is. The distribution and its logo, the kernel, the CPU, and
//! which weaknesses of the CPU the kernel knows about and whether it has covered them.
//!
//! Everything is read, never changed, from `/proc`, `/sys` and `os-release`, which anyone may read:
//! the panel runs unprivileged and there is no service of ours behind it.

use sysdeck_panel::PanelView;

mod draw;
mod fetch;
mod job;
mod kernel_org;
mod kernel_view;
mod logo;
mod model;
mod packages;
mod panel;
mod read;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "sysinfo";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::SysinfoPanel::new())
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
        assert_eq!(panel.icon(), "\u{f05a}");
        assert_eq!(t!("title", locale = "en-US"), "Sysinfo");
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
