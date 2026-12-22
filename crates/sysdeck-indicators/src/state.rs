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

/// Whether the keyring is open: a locked one is asked for its password before it gives anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyring {
    Locked,
    Unlocked,
}

/// Whether the clipboard history keeps what is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clipboard {
    Keeping,
    Paused,
}

/// What the printers of the user are doing that is worth a glance: there is no such state while
/// all is quiet. Failed jobs are those of the last day; the numbers are the jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Printing {
    Queued(u32),
    Printing(u32),
    /// A printer needs someone (paper, ink, a cover).
    Attention,
    Failed(u32),
}

/// How the system backups stand, as `sysdeck-backup-watch` says it (numbers and no name): there is no
/// such state while nothing is backed up or while that service is not running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backups {
    /// All is as often as it is asked: how long ago the oldest last good copy was, in seconds, if
    /// there is one.
    Fine(Option<u64>),
    /// A run goes.
    Running,
    /// Sources that are late.
    Late(u32),
    /// Sources whose disk is away.
    Away(u32),
    /// Sources that fail (none when what fails is not a source: the list, the profile).
    Failing(u32),
    /// No source fails, but a check or a restore test of the repository found the data bad: the copies
    /// may not be restorable.
    Integrity,
    /// The last round of maintenance was cut by the disk or the destination going away: not damage, and
    /// nothing is told of it besides this.
    Interrupted,
    /// No round of the maintenance has looked at the data for two weeks: the checks are not running.
    Stale,
    /// The service of the system did not answer the last time: what is known is old.
    Unknown,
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
    /// The keyring of the session: there is none when no vault was ever made.
    Keyring(Keyring),
    /// The history of the clipboard: there is none when the service is not running.
    Clipboard(Clipboard),
    /// The printers of the user: there is none while nothing is going on.
    Printing(Printing),
    /// The system backups: there is none while nothing is backed up.
    Backups(Backups),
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
            State::Keyring(_) => Indicator::Keyring,
            State::Clipboard(_) => Indicator::Clipboard,
            State::Printing(_) => Indicator::Printing,
            State::Backups(_) => Indicator::Backups,
            State::Power => Indicator::Power,
        }
    }
}
