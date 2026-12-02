//! The Settings panel: the colors, the icons and which modules are on. It edits the
//! configuration file of the user (`sysdeck_core::config`), and what can change at once does.

use sysdeck_core::config::{Config, Store};
use sysdeck_panel::PanelView;

mod draw;
mod job;
mod model;
mod panel;

pub use model::Module;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "settings";

/// What the shell knows that the panel shows: the modules there are, what the file says,
/// where it is and what was wrong with it.
pub struct Setup {
    pub modules: Vec<Module>,
    pub config: Config,
    pub store: Option<Store>,
    pub problem: Option<String>,
}

pub fn panel(setup: Setup) -> Box<dyn PanelView> {
    Box::new(panel::SettingsPanel::new(setup))
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel(Setup {
            modules: vec![],
            config: Config::default(),
            store: None,
            problem: None,
        });
        assert_eq!(panel.id(), ID);
        assert_eq!(panel.icon(), "\u{f013}");
        assert_eq!(t!("title", locale = "en-US"), "Settings");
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
