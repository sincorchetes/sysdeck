//! The Sensors panel: temperatures, fans, voltages, currents, power, frequencies and the load
//! of the GPU, with a graph of how each has gone.
//!
//! Everything is read from `/sys`, which the kernel makes readable by anyone for these: the
//! panel runs unprivileged and starts no process. Changing anything (a fan, a limit) is not
//! here: it would need a service of its own.

use sysdeck_panel::PanelView;

mod control;
mod draw;
mod gpu;
mod history;
mod job;
mod model;
mod nvidia;
mod panel;
mod sysfs;
#[cfg(test)]
mod tree;

rust_i18n::i18n!("locales", fallback = "en-US");

/// Id that routes messages to this panel.
pub const ID: &str = "sensors";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::SensorsPanel::new())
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
        assert_eq!(panel.icon(), "\u{f2c9}");
        assert_eq!(t!("title", locale = "en-US"), "Sensors");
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
