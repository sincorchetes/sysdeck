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
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn titles_are_the_english_names() {
        let titles: Vec<_> = Panel::ALL.iter().map(|p| p.title()).collect();
        assert_eq!(
            titles,
            ["Bluetooth", "WiFi", "Ethernet", "VPN", "Audio", "Firewall"]
        );
    }

    #[test]
    fn icons_are_single_distinct_glyphs() {
        let icons: HashSet<_> = Panel::ALL.iter().map(|p| p.icon()).collect();
        assert_eq!(icons.len(), Panel::ALL.len());
        assert!(icons.iter().all(|i| i.chars().count() == 1));
    }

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
                "unit.active",
                "unit.reloading",
                "unit.inactive",
                "unit.failed",
                "unit.activating",
                "unit.deactivating",
                "unit.maintenance",
                "firewall.loading",
                "firewall.error",
                "firewall.backend",
                "firewall.no_backend",
                "firewall.service",
                "firewall.tab_status",
                "firewall.tab_all",
                "firewall.any_interface",
                "firewall.rules_loading",
                "firewall.rules_empty",
                "firewall.rules_denied",
                "firewall.rules_unavailable",
                "firewall.rules_error",
                "firewall.out_interface",
                "firewall.counters",
                "verdict.accept",
                "verdict.drop",
                "verdict.reject",
                "verdict.return",
                "verdict.queue",
                "verdict.continue",
                "verdict.jump",
                "ui.not_implemented",
                "ui.help_sidebar",
                "ui.help_work",
            ] {
                let out = t!(key, locale = locale);
                assert!(!out.contains(key), "{locale} is missing {key}");
            }
        }
    }
}
