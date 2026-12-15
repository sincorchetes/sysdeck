//! Whose menu is open, and so who is told of a choice.

use sysdeck_core::bar_indicators::Indicator;
use sysdeck_tray::Address;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// An app of the tray, which draws nothing and says what is in it.
    Tray { address: Address, path: String },
    /// An indicator of the bar, which makes its own.
    Indicator(Indicator),
}

/// What the entry ids of an indicator's menu stand for, as it was read when the menu was
/// built: an entry is never found by its place in what the server lists now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Pins {
    #[default]
    None,
    /// Names the server gave (the outputs of the sound).
    Names(Vec<String>),
    /// Bluetooth devices as they were seen.
    Devices(Vec<sysdeck_bluetooth::indicator::Pin>),
    /// Wired interfaces as they were seen.
    Wires(Vec<sysdeck_ethernet::indicator::Pin>),
    /// VPNs as they were seen.
    Vpns(Vec<sysdeck_vpn::indicator::Pin>),
    /// Networks as they were seen.
    Networks(Vec<sysdeck_wifi::indicator::Pin>),
    /// Power profiles, savings and ways to charge as they were seen.
    Power(Vec<sysdeck_power::indicator::Pin>),
}
