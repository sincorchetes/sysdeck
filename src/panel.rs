/// Secciones del panel izquierdo.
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

    pub fn title(self) -> &'static str {
        match self {
            Panel::Bluetooth => "Bluetooth",
            Panel::Wifi => "WiFi",
            Panel::Ethernet => "Ethernet",
            Panel::Vpn => "VPN",
            Panel::Audio => "Audio",
            Panel::Firewall => "Firewall",
        }
    }

    /// Icono Nerd Font.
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
