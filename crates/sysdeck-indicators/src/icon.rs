//! The glyph and the color role of each state. The glyphs are those of the font "Sysdeck Icons"
//! (`docs/design/icon-font.md`); the roles are named, never values, so the bar paints them with
//! the profile the user chose.

use crate::state::{
    Backups, Bluetooth, Clipboard, Ethernet, Keyring, Mode, Playback, Printing, Record, Sound,
    State, Vpn, Wifi,
};

/// Which color of the profile an icon is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Off or idle.
    Muted,
    /// On and in use.
    Text,
    /// Something is connected that the user chose.
    Accent,
    /// Something is not as it should be and needs a look: a backup that is late.
    Warn,
    Bad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon {
    pub glyph: char,
    pub tone: Tone,
}

/// The glyphs the indicators and their menus draw.
pub mod glyph {
    pub const WIFI: char = '\u{f1eb}';
    pub const ETHERNET: char = '\u{f6ff}';
    pub const VPN: char = '\u{f132}';
    pub const BLUETOOTH: char = '\u{f293}';
    pub const VOLUME: char = '\u{f028}';
    pub const VOLUME_OFF: char = '\u{f026}';
    pub const MICROPHONE: char = '\u{f130}';
    pub const MICROPHONE_OFF: char = '\u{f131}';
    pub const RECORD: char = '\u{f111}';
    pub const PLAY: char = '\u{f04b}';
    pub const PAUSE: char = '\u{f04c}';
    pub const LEAF: char = '\u{f06c}';
    pub const BALANCE: char = '\u{f10c}';
    /// The bolt of the Power panel.
    pub const BOLT: char = '\u{f0e7}';
    /// The lock and the key of the keyring.
    pub const LOCK: char = '\u{f023}';
    pub const KEY: char = '\u{f084}';
    /// The printer.
    pub const PRINTER: char = '\u{f02f}';
    /// A drive and the arrow that goes round: the system backups (also the icon of their panel).
    pub const BACKUP: char = '\u{f187}';
    /// The clipboard.
    pub const CLIPBOARD: char = '\u{f328}';
    /// The same glyph the Session menu draws for power off.
    pub const POWER: char = '\u{f011}';
}

impl State {
    pub fn icon(self) -> Icon {
        let (glyph, tone) = match self {
            State::Wifi(Wifi::Connected) => (glyph::WIFI, Tone::Text),
            State::Wifi(_) => (glyph::WIFI, Tone::Muted),
            State::Ethernet(Ethernet::Connected) => (glyph::ETHERNET, Tone::Text),
            State::Ethernet(Ethernet::Unplugged) => (glyph::ETHERNET, Tone::Muted),
            State::Vpn(Vpn::Up) => (glyph::VPN, Tone::Text),
            State::Vpn(Vpn::Down) => (glyph::VPN, Tone::Muted),
            State::Bluetooth(Bluetooth::Connected) => (glyph::BLUETOOTH, Tone::Accent),
            State::Bluetooth(Bluetooth::On) => (glyph::BLUETOOTH, Tone::Text),
            State::Bluetooth(Bluetooth::Off) => (glyph::BLUETOOTH, Tone::Muted),
            State::Sound(Sound::Muted) => (glyph::VOLUME_OFF, Tone::Muted),
            State::Sound(Sound::Level(_)) => (glyph::VOLUME, Tone::Text),
            State::Record(Record::Recording) => (glyph::RECORD, Tone::Bad),
            State::Record(Record::Idle) => (glyph::RECORD, Tone::Muted),
            State::Player(Playback::Playing) => (glyph::PLAY, Tone::Accent),
            State::Player(Playback::Paused) => (glyph::PAUSE, Tone::Text),
            State::Player(Playback::Stopped) => (glyph::PLAY, Tone::Muted),
            State::Profile(Mode::Saver) => (glyph::LEAF, Tone::Accent),
            State::Profile(Mode::Balanced) => (glyph::BALANCE, Tone::Text),
            State::Profile(Mode::Performance) => (glyph::BOLT, Tone::Accent),
            State::Keyring(Keyring::Unlocked) => (glyph::KEY, Tone::Accent),
            State::Keyring(Keyring::Locked) => (glyph::LOCK, Tone::Muted),
            State::Clipboard(Clipboard::Keeping) => (glyph::CLIPBOARD, Tone::Text),
            State::Clipboard(Clipboard::Paused) => (glyph::CLIPBOARD, Tone::Muted),
            State::Printing(Printing::Failed(_) | Printing::Attention) => {
                (glyph::PRINTER, Tone::Bad)
            }
            State::Printing(Printing::Printing(_)) => (glyph::PRINTER, Tone::Accent),
            State::Printing(Printing::Queued(_)) => (glyph::PRINTER, Tone::Text),
            State::Backups(Backups::Failing(_) | Backups::Integrity) => (glyph::BACKUP, Tone::Bad),
            State::Backups(
                Backups::Late(_) | Backups::Away(_) | Backups::Interrupted | Backups::Stale,
            ) => (glyph::BACKUP, Tone::Warn),
            State::Backups(Backups::Running) => (glyph::BACKUP, Tone::Accent),
            State::Backups(Backups::Fine(_) | Backups::Unknown) => (glyph::BACKUP, Tone::Muted),
            State::Power => (glyph::POWER, Tone::Text),
        };
        Icon { glyph, tone }
    }
}

#[cfg(test)]
mod tests;
