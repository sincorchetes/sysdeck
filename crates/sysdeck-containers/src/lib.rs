//! The Containers panel: rootless-first Podman and Docker management over local Unix domain
//! sockets (`$XDG_RUNTIME_DIR/podman/podman.sock`, `$XDG_RUNTIME_DIR/docker.sock`,
//! `/run/podman/podman.sock`, `/run/docker.sock`).
//!
//! Runs completely unprivileged with no custom daemon, no capabilities, and no arbitrary container
//! creation or host bind-mounting.

rust_i18n::i18n!("locales", fallback = "en-US");

pub mod backend;
mod draw;
pub mod http;
mod job;
pub mod model;
pub mod nixos;
mod panel;
pub mod safety;

use sysdeck_panel::PanelView;

pub use panel::ContainersPanel;

pub const ID: &str = "containers";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(ContainersPanel::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        rust_i18n::set_locale("en-US");
        let p = panel();
        assert_eq!(p.id(), "containers");
        assert_eq!(p.title(), "Containers");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        sysdeck_testutil::assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
