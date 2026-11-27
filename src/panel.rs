use std::borrow::Cow;

use rust_i18n::t;

/// Sections of the left-hand panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Bluetooth,
    Wifi,
    Ethernet,
    Vpn,
    Audio,
    Firewall,
}

impl Panel {
    pub const ALL: [Panel; 6] = [
        Panel::Bluetooth,
        Panel::Wifi,
        Panel::Ethernet,
        Panel::Vpn,
        Panel::Audio,
        Panel::Firewall,
    ];

    /// Localized title.
    pub fn title(self) -> Cow<'static, str> {
        match self {
            Panel::Bluetooth => t!("panel.bluetooth"),
            Panel::Wifi => t!("panel.wifi"),
            Panel::Ethernet => t!("panel.ethernet"),
            Panel::Vpn => t!("panel.vpn"),
            Panel::Audio => t!("panel.audio"),
            Panel::Firewall => t!("panel.firewall"),
        }
    }

    /// Nerd Font icon.
    pub fn icon(self) -> &'static str {
        match self {
            Panel::Bluetooth => "\u{f293}",
            Panel::Wifi => "\u{f1eb}",
            Panel::Ethernet => "\u{f6ff}",
            Panel::Vpn => "\u{f023}",
            Panel::Audio => "\u{f028}",
            Panel::Firewall => "\u{f132}",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_translates_every_panel() {
        for locale in rust_i18n::available_locales!() {
            for key in [
                "panel.bluetooth",
                "panel.wifi",
                "panel.ethernet",
                "panel.vpn",
                "panel.audio",
                "panel.firewall",
                "ui.not_implemented",
                "ui.help",
            ] {
                let out = t!(key, locale = locale);
                assert!(!out.contains(key), "{locale} is missing {key}");
            }
        }
    }
}
