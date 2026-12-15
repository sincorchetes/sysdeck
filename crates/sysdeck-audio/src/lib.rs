//! The Audio panel: the outputs, inputs, applications and cards of PipeWire, with their
//! volume, and what to use by default. It talks to `pipewire-pulse` (see `sysdeck-sound`).

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod draw;
mod job;
pub mod keys;
pub mod media;
// What the panel is written against lives in `sysdeck-sound`, shared with the bar.
pub(crate) use sysdeck_sound::{model, pulse, sound};
mod nixos;
mod panel;

/// Id that routes messages to this panel.
pub const ID: &str = "audio";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::AudioPanel::new())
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
        assert_eq!(panel.icon(), "\u{f028}");
        assert_eq!(t!("title", locale = "en-US"), "Audio");
        assert_eq!(t!("title", locale = "es-ES"), "Audio");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
