//! The Disks panel: physical drives, SMART health, partitions, LUKS volumes, mounted usage, and
//! safe partitioning and formatting over `org.freedesktop.UDisks2`.

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod draw;
mod job;
mod model;
mod nixos;
mod panel;
mod safety;
mod space;
mod storage;

pub const ID: &str = "disks";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::DisksPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "Disks");
        assert_eq!(t!("title", locale = "es-ES"), "Discos");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
