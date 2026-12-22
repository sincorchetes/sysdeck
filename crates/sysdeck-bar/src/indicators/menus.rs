//! The menu of each indicator, and what its entries do. Each of these blocks on the server it
//! asks, so they are only called from a thread of their own.

use sysdeck_core::bar_indicators::Indicator;
use sysdeck_indicators::{Sound, State};
use sysdeck_tray::Entry;

use super::{
    bluetooth_menu, clipboard_menu, ethernet_menu, keyring_menu, player_menu, profile_menu,
    record_menu, sound_menu, vpn_menu, wifi_menu,
};
use crate::menu::Pins;

/// The menu as it is now and what the ids of its entries stand for, or `None` when its
/// server does not answer.
pub fn read(which: Indicator) -> Option<(Entry, Pins)> {
    match which {
        Indicator::Sound => sound_menu::read().map(|(root, names)| (root, Pins::Names(names))),
        Indicator::Wifi => wifi_menu::read(),
        Indicator::Ethernet => ethernet_menu::read(),
        Indicator::Vpn => vpn_menu::read(),
        Indicator::Bluetooth => bluetooth_menu::read(),
        Indicator::Record => record_menu::read(),
        Indicator::Player => player_menu::read(),
        Indicator::Profile => profile_menu::read(),
        Indicator::Keyring => keyring_menu::read(),
        Indicator::Clipboard => clipboard_menu::read(),
        // Nothing opens from it yet: the window of the jobs is a step of its own.
        Indicator::Printing => None,
        // It has no menu of the bar: the left button opens the window of the panel, where a copy is
        // asked for with its confirmation.
        Indicator::Backups => None,
        // It has no menu of the bar: a click opens the window of the session.
        Indicator::Power => None,
    }
}

/// Whether opening the menu asks its server to look again, as the list of Wi-Fi networks is
/// read only then, and not while the menu is shut. What it finds comes some seconds later.
pub fn scans_on_open(which: Indicator) -> bool {
    which == Indicator::Wifi
}

/// Asks for the scan of [`scans_on_open`]. Says whether the server took it. Blocks.
pub fn scan() -> bool {
    wifi_menu::scan()
}

/// The entry of the menu that `Left` and `Right` move, if it has one.
pub fn slider(which: Indicator) -> Option<i32> {
    (which == Indicator::Sound).then_some(sound_menu::LEVEL)
}

/// What a middle click does with the indicator in `state`: the sound is muted or not. Says
/// whether something was done.
pub fn quick(state: State) -> bool {
    match state {
        State::Sound(sound) => sound_menu::toggle_mute(sound == Sound::Muted),
        State::Player(_) => player_menu::toggle(),
        _ => false,
    }
}

/// The entry `id` was chosen. Says whether something was done.
pub fn click(which: Indicator, id: i32, pins: &Pins) -> bool {
    match (which, pins) {
        (Indicator::Sound, Pins::Names(names)) => sound_menu::click(id, names),
        (Indicator::Wifi, pins) => wifi_menu::click(id, pins),
        (Indicator::Ethernet, pins) => ethernet_menu::click(id, pins),
        (Indicator::Vpn, pins) => vpn_menu::click(id, pins),
        (Indicator::Bluetooth, pins) => bluetooth_menu::click(id, pins),
        (Indicator::Record, pins) => record_menu::click(id, pins),
        (Indicator::Player, pins) => player_menu::click(id, pins),
        (Indicator::Profile, pins) => profile_menu::click(id, pins),
        (Indicator::Keyring, _) => keyring_menu::click(id),
        (Indicator::Clipboard, pins) => clipboard_menu::click(id, pins),
        _ => false,
    }
}

/// The slider `id` was moved a step. Says whether something was done.
pub fn adjust(which: Indicator, id: i32, up: bool) -> bool {
    match which {
        Indicator::Sound => id == sound_menu::LEVEL && sound_menu::adjust(up),
        _ => false,
    }
}
