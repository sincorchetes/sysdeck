//! The Packages panel: what is installed, what can be searched for, the versions of a package,
//! and installing, removing or changing the version of one.
//!
//! Like Updates it is a client of PackageKit (`sysdeck-packagekit`): reading asks for no
//! password; a change is first simulated, then asked for a yes, and only then made, from that
//! key press. On a declarative system (NixOS) the packages are decided in the configuration, so
//! the panel only looks.

use sysdeck_panel::PanelView;

mod act;
mod draw;
mod fetch;
mod file;
mod job;
mod package_file;
mod panel;
mod rpm;
mod source;
#[cfg(test)]
mod testing;
mod unsigned;
mod whole;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "packages";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::PackagesPanel::new())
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
        assert_eq!(panel.icon(), "\u{f1b2}");
        assert_eq!(t!("title", locale = "en-US"), "Packages");
        assert_eq!(t!("title", locale = "es-ES"), "Paquetes");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
