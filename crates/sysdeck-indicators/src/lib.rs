//! What the indicators of the bar show (Wi-Fi, VPN, Ethernet, sound, Bluetooth, recording) and
//! which of them are loaded. No graphics and no bus: the bar draws what is said here, and each
//! indicator reads its own world through a [`Source`]. See `docs/design/bar-indicators.md`.

#![forbid(unsafe_code)]

mod bank;
mod icon;
mod sound;
mod source;
mod state;
mod watcher;
mod wifi;

pub use bank::{Bank, Make};
pub use icon::{Icon, Tone, glyph};
pub use sound::PIPEWIRE;
pub use source::{Fake, Source};
pub use state::{Bluetooth, Ethernet, Record, Sound, State, Vpn, Wifi};
pub use watcher::{Server, Watcher};
pub use wifi::NETWORK_MANAGER;
