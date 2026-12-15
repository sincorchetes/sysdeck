//! The menu of the Ethernet indicator: the wired interfaces, each of which is connected or
//! taken down by choosing it. They are found by what was seen when the menu was built (the
//! pins), and each is checked again before it is touched (see `sysdeck_ethernet::indicator`).

use rust_i18n::t;
use sysdeck_ethernet::indicator::{self, Toggled, View, Wire};
use sysdeck_tray::{Entry, Toggle};

use super::entries::{entry, root_of, separator, short};
use super::window;
use crate::menu::Pins;

/// The first of the wires, numbered in the order they were seen.
const FIRST_WIRE: i32 = 100;
/// Opens the window of the Ethernet panel.
const OPEN_SETTINGS: i32 = 200;

fn wire_entry(id: i32, wire: &Wire) -> Entry {
    let mut label = short(&wire.name);
    match (&wire.address, wire.carrier) {
        (Some(address), _) => label.push_str(&format!("  {}", short(address))),
        (None, false) => label.push_str(&format!("  ({})", t!("bar.ethernet_no_cable"))),
        (None, true) => {}
    }
    Entry {
        // With no cable and nothing to take down, a choice would do nothing.
        enabled: wire.carrier || wire.connected,
        toggle: Some(Toggle::Check(wire.connected)),
        ..entry(id, label)
    }
}

/// The menu for `view`, and the wires its entries stand for.
pub fn build(view: &View) -> (Entry, Pins) {
    let mut children: Vec<Entry> = (FIRST_WIRE..)
        .zip(&view.wires)
        .map(|(id, wire)| wire_entry(id, wire))
        .collect();
    children.push(separator());
    children.push(entry(OPEN_SETTINGS, t!("bar.open_settings").into_owned()));
    let pins = view.wires.iter().map(|wire| wire.pin.clone()).collect();
    (root_of(children), Pins::Wires(pins))
}

/// The menu as it is now, if the machine has a wired interface. Blocks.
pub fn read() -> Option<(Entry, Pins)> {
    indicator::read().map(|view| build(&view))
}

/// Does what the entry `id` asks. Blocks. Says whether it was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    if id == OPEN_SETTINGS {
        return window::open(window::ETHERNET);
    }
    let Pins::Wires(seen) = pins else {
        return false;
    };
    let pin = usize::try_from(id - FIRST_WIRE)
        .ok()
        .and_then(|at| seen.get(at));
    pin.is_some_and(|pin| indicator::toggle(pin) == Toggled::Done)
}

#[cfg(test)]
mod tests;
