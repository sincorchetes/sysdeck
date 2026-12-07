//! The Firmware panel: inspecting UEFI/hardware firmware, refreshing signed LVFS metadata, and
//! installing remote or local `.cab` firmware archives through `org.freedesktop.fwupd`.

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod backend;
mod draw;
mod fetch;
mod job;
mod model;
mod nixos;
mod panel;
mod safety;

pub const ID: &str = "firmware";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::FirmwarePanel::new())
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let p = panel();
        assert_eq!(p.id(), ID);
        assert_eq!(t!("title", locale = "en-US"), "Firmware");
        assert_eq!(t!("title", locale = "es-ES"), "Firmware");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
