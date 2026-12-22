//! What the tooltip of an indicator says: its name, and what state it is in.

use rust_i18n::t;
use sysdeck_indicators::{
    Backups, Bluetooth, Clipboard, Ethernet, Keyring, Mode, Playback, Printing, Record, Sound,
    State, Vpn, Wifi,
};

use crate::tray::Words;

fn name(state: State) -> String {
    match state {
        State::Wifi(_) => t!("bar.tip_wifi"),
        State::Ethernet(_) => t!("bar.tip_ethernet"),
        State::Vpn(_) => t!("bar.tip_vpn"),
        State::Bluetooth(_) => t!("bar.tip_bluetooth"),
        State::Sound(_) => t!("bar.tip_sound"),
        State::Record(_) => t!("bar.tip_record"),
        State::Player(_) => t!("bar.tip_player"),
        State::Profile(_) => t!("bar.tip_profile"),
        State::Keyring(_) => t!("bar.tip_keyring"),
        State::Clipboard(_) => t!("bar.tip_clipboard"),
        State::Printing(_) => t!("bar.tip_printing"),
        State::Backups(_) => t!("bar.tip_backups"),
        State::Power => t!("bar.tip_power"),
    }
    .into_owned()
}

fn said(state: State) -> String {
    match state {
        State::Wifi(Wifi::Off) | State::Vpn(Vpn::Down) | State::Bluetooth(Bluetooth::Off) => {
            t!("bar.state_off")
        }
        State::Wifi(Wifi::Disconnected) | State::Ethernet(Ethernet::Unplugged) => {
            t!("bar.state_not_connected")
        }
        State::Wifi(Wifi::Connected) | State::Ethernet(Ethernet::Connected) => {
            t!("bar.state_connected")
        }
        State::Vpn(Vpn::Up) | State::Bluetooth(Bluetooth::On) => t!("bar.state_on"),
        State::Bluetooth(Bluetooth::Connected) => t!("bar.state_device_connected"),
        State::Sound(Sound::Muted) => t!("bar.sound_muted"),
        State::Sound(Sound::Level(percent)) => t!("bar.state_volume", percent = percent),
        State::Record(Record::Idle) => t!("bar.state_not_recording"),
        State::Record(Record::Recording) => t!("bar.state_recording"),
        State::Player(Playback::Playing) => t!("bar.state_playing"),
        State::Player(Playback::Paused) => t!("bar.state_paused"),
        State::Player(Playback::Stopped) => t!("bar.state_stopped"),
        State::Profile(Mode::Saver) => t!("bar.power_saver"),
        State::Profile(Mode::Balanced) => t!("bar.power_balanced"),
        State::Profile(Mode::Performance) => t!("bar.power_performance"),
        State::Clipboard(Clipboard::Keeping) => t!("bar.state_clipboard_keeping"),
        State::Clipboard(Clipboard::Paused) => t!("bar.state_clipboard_paused"),
        State::Keyring(Keyring::Locked) => t!("bar.state_keyring_locked"),
        State::Keyring(Keyring::Unlocked) => t!("bar.state_keyring_open"),
        State::Printing(Printing::Queued(jobs)) => t!("bar.state_printing_queued", count = jobs),
        State::Printing(Printing::Printing(jobs)) => t!("bar.state_printing_now", count = jobs),
        State::Printing(Printing::Attention) => t!("bar.state_printing_attention"),
        State::Printing(Printing::Failed(jobs)) => t!("bar.state_printing_failed", count = jobs),
        State::Backups(backups) => backups_said(backups),
        State::Power => t!("bar.state_power"),
    }
    .into_owned()
}

/// What the backups say, with no name of a source: how many need a look, or how long ago the oldest
/// good copy was.
fn backups_said(backups: Backups) -> std::borrow::Cow<'static, str> {
    match backups {
        Backups::Fine(Some(seconds)) if seconds < 3600 => t!("bar.state_backups_recent"),
        Backups::Fine(Some(seconds)) if seconds < 2 * 86_400 => {
            t!("bar.state_backups_hours", count = seconds / 3600)
        }
        Backups::Fine(Some(seconds)) => t!("bar.state_backups_days", count = seconds / 86_400),
        Backups::Fine(None) => t!("bar.state_backups_none"),
        Backups::Running => t!("bar.state_backups_running"),
        Backups::Late(sources) => t!("bar.state_backups_late", count = sources),
        Backups::Away(sources) => t!("bar.state_backups_away", count = sources),
        Backups::Failing(0) => t!("bar.state_backups_trouble"),
        Backups::Failing(sources) => t!("bar.state_backups_failing", count = sources),
        Backups::Integrity => t!("bar.state_backups_integrity"),
        Backups::Interrupted => t!("bar.state_backups_interrupted"),
        Backups::Stale => t!("bar.state_backups_stale"),
        Backups::Unknown => t!("bar.state_backups_unknown"),
    }
}

/// The tooltip of the indicator that is in `state`: no picture, its name and its state.
pub fn words(state: State) -> Words {
    Words {
        picture: None,
        title: name(state),
        text: said(state),
    }
}

#[cfg(test)]
mod tests;
