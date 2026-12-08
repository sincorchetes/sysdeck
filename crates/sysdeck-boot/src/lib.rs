//! The Boot panel: how the machine started, and what it does the next time it does.
//!
//! The firmware and loader are read from the EFI variables and the kernel command line,
//! unprivileged. The choice for the next boot is asked of `systemd-logind`, which asks polkit
//! itself. sysdeck never restarts the machine.

use sysdeck_panel::PanelView;

mod bus;
mod commands;
mod draw;
mod efi;
mod grub;
mod job;
mod nixos;
mod panel;
mod read;
mod rows;
mod shortcuts;
mod tabs;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "boot";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::BootPanel::new())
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
        assert_eq!(panel.icon(), "\u{f04b}");
        assert_eq!(t!("title", locale = "en-US"), "Boot");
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
