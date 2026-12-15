//! What each indicator can be in. Words for them are the bar's, so a state is only a name.

use sysdeck_core::bar_indicators::Indicator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wifi {
    Off,
    Disconnected,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ethernet {
    Unplugged,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vpn {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bluetooth {
    Off,
    On,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Muted,
    /// The volume of the default output, in percent.
    Level(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Record {
    Idle,
    Recording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playback {
    Stopped,
    Paused,
    Playing,
}

/// How the machine is set to spend power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}

/// What one indicator shows now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Wifi(Wifi),
    Ethernet(Ethernet),
    Vpn(Vpn),
    Bluetooth(Bluetooth),
    Sound(Sound),
    Record(Record),
    /// The media player that is the one to act on: there is none when the icon is left out.
    Player(Playback),
    Profile(Mode),
    /// The menu of the session (lock, log out, suspend, reboot, power off): nothing to read.
    Power,
}

impl State {
    pub fn indicator(self) -> Indicator {
        match self {
            State::Wifi(_) => Indicator::Wifi,
            State::Ethernet(_) => Indicator::Ethernet,
            State::Vpn(_) => Indicator::Vpn,
            State::Bluetooth(_) => Indicator::Bluetooth,
            State::Sound(_) => Indicator::Sound,
            State::Record(_) => Indicator::Record,
            State::Player(_) => Indicator::Player,
            State::Profile(_) => Indicator::Profile,
            State::Power => Indicator::Power,
        }
    }
}
