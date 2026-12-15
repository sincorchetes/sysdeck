//! The menu of the VPN indicator: the VPNs NetworkManager has saved, each of which is brought
//! up or down by choosing it. They are found by what was seen when the menu was built (the
//! pins), and each is checked again before it is touched (see `sysdeck_vpn::indicator`).

use rust_i18n::t;
use sysdeck_tray::{Entry as MenuEntry, Toggle};
use sysdeck_vpn::indicator::{self, Entry, Toggled, View};

use super::entries::{entry, root_of, separator, short};
use super::window;
use crate::menu::Pins;

/// The first of the VPNs, numbered in the order they were seen.
const FIRST_VPN: i32 = 100;
/// Opens the window of the VPN panel.
const OPEN_SETTINGS: i32 = 200;

fn vpn_entry(id: i32, vpn: &Entry) -> MenuEntry {
    MenuEntry {
        // One that is coming up or going down is left alone until it settles.
        enabled: !vpn.busy,
        toggle: Some(Toggle::Check(vpn.up)),
        ..entry(id, short(&vpn.name))
    }
}

/// The menu for `view`, and the VPNs its entries stand for.
pub fn build(view: &View) -> (MenuEntry, Pins) {
    let mut children: Vec<MenuEntry> = (FIRST_VPN..)
        .zip(&view.vpns)
        .map(|(id, vpn)| vpn_entry(id, vpn))
        .collect();
    children.push(separator());
    children.push(entry(OPEN_SETTINGS, t!("bar.open_settings").into_owned()));
    let pins = view.vpns.iter().map(|vpn| vpn.pin.clone()).collect();
    (root_of(children), Pins::Vpns(pins))
}

/// The menu as it is now, if there is a VPN saved. Blocks.
pub fn read() -> Option<(MenuEntry, Pins)> {
    indicator::read().map(|view| build(&view))
}

/// Does what the entry `id` asks. Blocks. Says whether it was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    if id == OPEN_SETTINGS {
        return window::open(window::VPN);
    }
    let Pins::Vpns(seen) = pins else {
        return false;
    };
    let pin = usize::try_from(id - FIRST_VPN)
        .ok()
        .and_then(|at| seen.get(at));
    pin.is_some_and(|pin| indicator::toggle(pin) == Toggled::Done)
}

#[cfg(test)]
mod tests;
