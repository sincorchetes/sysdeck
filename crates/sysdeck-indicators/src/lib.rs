//! What the indicators of the bar show (Wi-Fi, VPN, Ethernet, sound, Bluetooth, recording) and
//! which of them are loaded. No graphics and no bus: the bar draws what is said here, and each
//! indicator reads its own world through a [`Source`]. See `docs/design/bar-indicators.md`.

#![forbid(unsafe_code)]

mod backups;
mod bank;
mod bluetooth;
mod clipboard;
mod ethernet;
mod icon;
mod keyring;
mod player;
mod power;
mod printing;
mod profile;
mod record;
mod sound;
mod source;
mod state;
mod vpn;
mod watcher;
mod wifi;

pub use backups::SESSION_BUS as BACKUPS;
pub use bank::{Bank, Make};
pub use bluetooth::BLUEZ;
pub use clipboard::SESSION_BUS as CLIPBOARD;
pub use ethernet::NETWORK_MANAGER as ETHERNET;
pub use icon::{Icon, Tone, glyph};
pub use keyring::SESSION_BUS as KEYRING;
pub use player::MPRIS;
pub use power::Power;
pub use printing::SESSION_BUS as PRINTING;
pub use profile::POWER_DAEMON;
pub use record::COMPOSITOR;
pub use sound::PIPEWIRE;
pub use source::{Fake, Source};
pub use state::{
    Backups, Bluetooth, Clipboard, Ethernet, Keyring, Mode, Playback, Printing, Record, Sound,
    State, Vpn, Wifi,
};
pub use vpn::NETWORK_MANAGER as VPN;
pub use watcher::{Server, Watcher};
pub use wifi::NETWORK_MANAGER;
