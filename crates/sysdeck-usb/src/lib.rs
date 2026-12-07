//! The USB & Thunderbolt panel: physical USB peripherals (`/sys/bus/usb/devices`), USBGuard
//! authorization policies (`org.usbguard1`), and Thunderbolt / USB4 device authorization and
//! enrollment (`org.freedesktop.bolt`).

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod backend;
mod draw;
mod job;
mod model;
mod nixos;
mod panel;
mod safety;
mod sysfs;

pub const ID: &str = "usb";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::UsbPanel::new())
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
        assert_eq!(t!("title", locale = "en-US"), "USB");
        assert_eq!(t!("title", locale = "es-ES"), "USB");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
