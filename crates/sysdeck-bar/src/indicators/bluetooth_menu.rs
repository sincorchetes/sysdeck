//! The menu of the Bluetooth indicator: the adapter, the devices around, looking for more and
//! being found. The devices are found by what was seen when the menu was built (the pins), and
//! each is checked again before it is touched (see `sysdeck_bluetooth::indicator`). A device that
//! is not paired is paired in the window of the panel, which has the agent that asks for the PIN.

use rust_i18n::t;
use sysdeck_bluetooth::indicator::{self, Chosen, Dev, View};
use sysdeck_tray::{Entry, Toggle};

use super::entries::{entry, root_of, separator, short};
use super::window;
use crate::menu::Pins;

const POWER_OFF: i32 = 1;
const POWER_ON: i32 = 2;
const SEARCH_ON: i32 = 3;
const SEARCH_OFF: i32 = 4;
const FOUND_ON: i32 = 5;
const FOUND_OFF: i32 = 6;
/// The first of the devices, numbered in the order they were seen.
const FIRST_DEVICE: i32 = 100;
/// Opens the window of the Bluetooth panel.
const OPEN_SETTINGS: i32 = 200;

fn device_entry(id: i32, device: &Dev) -> Entry {
    let mut label = short(&device.name);
    if let Some(battery) = device.battery {
        label.push_str(&format!("  {battery}%"));
    }
    if !device.paired {
        label.push_str(&format!("  ({})", t!("bar.bluetooth_pair")));
    }
    Entry {
        toggle: Some(Toggle::Check(device.connected)),
        ..entry(id, label)
    }
}

/// The menu for `view`, and the devices its entries stand for.
pub fn build(view: &View) -> (Entry, Pins) {
    let mut children = Vec::new();
    let mut pins = Vec::new();
    if !view.powered {
        children.push(entry(POWER_ON, t!("bar.bluetooth_on").into_owned()));
    } else {
        children.push(entry(POWER_OFF, t!("bar.bluetooth_off").into_owned()));
        children.push(separator());
        if view.devices.is_empty() {
            children.push(Entry {
                enabled: false,
                ..entry(0, t!("bar.bluetooth_none").into_owned())
            });
        }
        for (id, device) in (FIRST_DEVICE..).zip(&view.devices) {
            children.push(device_entry(id, device));
            pins.push(device.pin.clone());
        }
        children.push(separator());
        children.push(if view.searching {
            entry(SEARCH_OFF, t!("bar.bluetooth_search_stop").into_owned())
        } else {
            entry(SEARCH_ON, t!("bar.bluetooth_search").into_owned())
        });
        children.push(if view.discoverable {
            entry(FOUND_OFF, t!("bar.bluetooth_found_stop").into_owned())
        } else {
            entry(FOUND_ON, t!("bar.bluetooth_found").into_owned())
        });
    }
    children.push(separator());
    children.push(entry(OPEN_SETTINGS, t!("bar.open_settings").into_owned()));
    (root_of(children), Pins::Devices(pins))
}

/// The menu as it is now, if the machine has an adapter. Blocks.
pub fn read() -> Option<(Entry, Pins)> {
    indicator::read().map(|view| build(&view))
}

/// Does what the entry `id` asks. Blocks. Says whether it was done.
pub fn click(id: i32, pins: &Pins) -> bool {
    match id {
        POWER_ON => indicator::set_power(true),
        POWER_OFF => indicator::set_power(false),
        SEARCH_ON => indicator::search(true),
        SEARCH_OFF => indicator::search(false),
        FOUND_ON => indicator::set_discoverable(true),
        FOUND_OFF => indicator::set_discoverable(false),
        OPEN_SETTINGS => window::open(window::BLUETOOTH),
        FIRST_DEVICE.. => {
            let Pins::Devices(seen) = pins else {
                return false;
            };
            let Some(pin) = usize::try_from(id - FIRST_DEVICE)
                .ok()
                .and_then(|at| seen.get(at))
            else {
                return false;
            };
            match indicator::choose(pin) {
                Chosen::Done => true,
                Chosen::NeedsPairing => window::open(window::BLUETOOTH),
                Chosen::Changed | Chosen::Failed => false,
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
