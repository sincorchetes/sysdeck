//! The icon of a module in the list: its own, or a plain letter on a console whose font has
//! none. The letters are the shell's, so a panel does not need to know about consoles.

use sysdeck_panel::{PanelView, look};

pub fn icon(panel: &dyn PanelView) -> &'static str {
    if look::ascii_icons() {
        letter(panel.id())
    } else {
        panel.icon()
    }
}

/// The letter of the module with this id; `?` for one that has none.
pub fn letter(id: &str) -> &'static str {
    match id {
        "bluetooth" => "B",
        "wifi" => "W",
        "ethernet" => "E",
        "virtual" => "V",
        "mobile" => "M",
        "vpn" => "P",
        "audio" => "A",
        "firewall" => "F",
        "tasks" => "T",
        "power" => "O",
        "sensors" => "H",
        "services" => "U",
        "security" => "X",
        "files" => "D",
        "terminal" => ">",
        "settings" => "S",
        "users" => "R",
        "sshkeys" => "J",
        "disks" => "K",
        "volumes" => "Q",
        "usb" => "C",
        "firmware" => "I",
        "containers" => "N",
        "apps" => "L",
        "sysctl" => "Y",
        "boot" => "G",
        "networkd" => "Z",
        _ => "?",
    }
}

#[cfg(test)]
mod tests;
