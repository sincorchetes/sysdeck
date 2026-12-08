//! The Apps panel: launches favorite and XDG `.desktop` applications as transient systemd user
//! units (`org.freedesktop.systemd1.Manager.StartTransientUnit` in `app.slice`, with zero direct
//! process forks or shell invocations) and hands `Terminal=true` CLI tools safely to the Terminal
//! panel.

rust_i18n::i18n!("locales", fallback = "en-US");

pub mod backend;
pub mod desktop;
mod draw;
mod job;
pub mod model;
mod panel;

use sysdeck_panel::PanelView;

pub use panel::AppsPanel;

pub const ID: &str = "apps";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(AppsPanel::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        rust_i18n::set_locale("en-US");
        let p = panel();
        assert_eq!(p.id(), "apps");
        assert_eq!(p.title(), "Apps");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        sysdeck_testutil::assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
