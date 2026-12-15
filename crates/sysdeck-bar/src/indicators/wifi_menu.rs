//! The menu of the Wi-Fi indicator: the radio, the networks in range and what can be done
//! with the link. The networks are found by what was seen when the menu was built (the pins),
//! and each is checked again before it is joined (see `sysdeck_wifi::indicator`).

use rust_i18n::t;
use sysdeck_tray::{Entry, Toggle};
use sysdeck_wifi::indicator::{self, Joined, Link, Net, Radio, View};

use super::entries::{entry, root_of, separator, short};
use super::window;
use crate::menu::Pins;

const RADIO_OFF: i32 = 1;
const RADIO_ON: i32 = 2;
const SCAN: i32 = 3;
const DISCONNECT: i32 = 4;
/// Opens the window of the Wi-Fi panel.
const OPEN_SETTINGS: i32 = 200;
/// The first of the networks, numbered in the order they were seen.
const FIRST_NETWORK: i32 = 100;

/// The strength of a signal as bars that grow.
pub fn bars(strength: u8) -> &'static str {
    match strength {
        0..=24 => "▂",
        25..=49 => "▂▄",
        50..=74 => "▂▄▆",
        _ => "▂▄▆█",
    }
}

/// A network is joined from the menu if no password is needed: it has a profile or it is
/// open. For the others, choosing them opens the window of the panel, which asks for one.
fn needs_the_window(net: &Net) -> bool {
    !net.saved && net.secured
}

fn network_entry(id: i32, net: &Net) -> Entry {
    let mut label = format!("{}  {}", short(&net.ssid), bars(net.strength));
    if needs_the_window(net) {
        label.push_str(&format!("  ({})", t!("bar.wifi_password")));
    }
    Entry {
        toggle: Some(Toggle::Radio(net.active)),
        ..entry(id, label)
    }
}

/// The menu for `view`, and the networks its entries stand for.
pub fn build(view: &View) -> (Entry, Pins) {
    let mut children = Vec::new();
    match view.radio {
        Radio::On => children.push(entry(RADIO_OFF, t!("bar.wifi_off").into_owned())),
        Radio::Off => children.push(entry(RADIO_ON, t!("bar.wifi_on").into_owned())),
        Radio::Blocked => children.push(Entry {
            enabled: false,
            ..entry(0, t!("bar.wifi_blocked").into_owned())
        }),
    }
    let mut pins = Vec::new();
    if view.radio == Radio::On {
        children.push(separator());
        if view.networks.is_empty() {
            children.push(Entry {
                enabled: false,
                ..entry(0, t!("bar.wifi_none").into_owned())
            });
        }
        for (id, net) in (FIRST_NETWORK..).zip(&view.networks) {
            children.push(network_entry(id, net));
            pins.push(net.pin.clone());
        }
        children.push(separator());
        children.push(entry(SCAN, t!("bar.wifi_scan").into_owned()));
        if view.link == Link::Connected {
            children.push(entry(DISCONNECT, t!("bar.wifi_disconnect").into_owned()));
        }
    }
    children.push(separator());
    children.push(entry(OPEN_SETTINGS, t!("bar.open_settings").into_owned()));
    (root_of(children), Pins::Networks(pins))
}

/// The menu as it is now, if the machine has Wi-Fi. Blocks.
pub fn read() -> Option<(Entry, Pins)> {
    indicator::read().map(|view| build(&view))
}

/// Looks for networks again. Blocks. Says whether NetworkManager took it.
pub fn scan() -> bool {
    indicator::scan()
}

/// Does what the entry `id` asks. Blocks. Says whether it was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    match id {
        RADIO_OFF => indicator::set_radio(false),
        RADIO_ON => indicator::set_radio(true),
        SCAN => scan(),
        OPEN_SETTINGS => window::open(window::WIFI),
        DISCONNECT => indicator::disconnect(),
        FIRST_NETWORK.. => {
            let Pins::Networks(seen) = pins else {
                return false;
            };
            let pin = usize::try_from(id - FIRST_NETWORK)
                .ok()
                .and_then(|at| seen.get(at));
            let Some(pin) = pin else {
                return false;
            };
            match indicator::connect(pin) {
                Joined::Done => true,
                Joined::NeedsSecret => window::open(window::WIFI),
                Joined::Changed | Joined::Failed => false,
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
