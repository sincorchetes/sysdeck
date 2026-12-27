//! What the panel knows about mobile broadband: the modems and the profiles that say how to
//! connect them.

use sysdeck_core::{gsm_profile::GsmProfile, typed::Typed};

/// Most modems kept. A machine has one or two.
pub const MAX_MODEMS: usize = 8;
/// Most addresses kept per modem.
pub const MAX_ADDRESSES: usize = 4;
/// Longest name kept, in characters.
pub const MAX_NAME: usize = 64;

/// What the modem is doing, in the four ways the user needs to tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Not usable: unmanaged, or without a driver.
    Unavailable,
    Disconnected,
    Connecting,
    Connected,
}

/// Whether the SIM wants a code before it can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    Unknown,
    /// It is ready.
    None,
    /// It wants its PIN.
    Pin,
    /// It wants its PUK: too many wrong PINs were tried, which only the operator's code frees.
    Puk,
    Other,
}

/// The generation of network the modem is registered on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Technology {
    Unknown,
    Gsm,
    Umts,
    Lte,
    Nr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modem {
    /// Its device in NetworkManager, which is how it is told what to do.
    pub path: String,
    pub name: String,
    pub state: LinkState,
    pub operator: Option<String>,
    pub technology: Technology,
    /// Signal quality in percent, when the modem says.
    pub signal: Option<u8>,
    pub lock: Lock,
    /// The SIM in ModemManager, which is where its PIN is sent.
    pub sim: Option<String>,
    /// IPv4 addresses with their prefix, once connected.
    pub addresses: Vec<String>,
}

/// A saved mobile broadband profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub path: String,
    pub gsm: GsmProfile,
    /// The uuid of the profile when it was read: what a delete is checked against.
    pub uuid: Option<String>,
}

/// A profile the user is being asked about deleting: where it is, who it is (the path can be
/// handed out again to another profile, the uuid cannot) and the name for the question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleting {
    pub path: String,
    pub uuid: String,
    pub name: String,
}

impl Deleting {
    /// `None` for a profile that has no uuid to be pinned by.
    pub fn of(profile: &Profile) -> Option<Self> {
        Some(Self {
            path: profile.path.clone(),
            uuid: profile.uuid.clone()?,
            name: profile.gsm.name.clone(),
        })
    }
}

/// A PIN. It never shows in `Debug`, so it cannot end up in a log or a panic message, and it is
/// wiped when it is dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Pin(Typed);

impl Pin {
    /// `None` unless it is 4 to 8 digits.
    pub fn new(text: &str) -> Option<Self> {
        sysdeck_core::gsm_profile::is_pin(text).then(|| Self(Typed::of(text)))
    }

    pub fn expose(&self) -> &str {
        self.0.expose()
    }
}

impl std::fmt::Debug for Pin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pin(..)")
    }
}

/// Everything about mobile broadband at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Connected modems first, then by name.
    pub modems: Vec<Modem>,
    /// By name.
    pub profiles: Vec<Profile>,
}

/// What a line of the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Modem(usize),
    Profile(usize),
}

impl Snapshot {
    /// The lines of the list: the modems, then the profiles.
    pub fn rows(&self) -> Vec<Row> {
        (0..self.modems.len())
            .map(Row::Modem)
            .chain((0..self.profiles.len()).map(Row::Profile))
            .collect()
    }

    /// The key a row is remembered by, so the cursor stays on it when the list reorders.
    pub fn key(&self, row: Row) -> String {
        match row {
            Row::Modem(at) => format!("m:{}", self.modems[at].path),
            Row::Profile(at) => format!("p:{}", self.profiles[at].path),
        }
    }
}

/// Sorts into the order of the list and drops what is past the limit.
pub fn arrange(mut modems: Vec<Modem>, mut profiles: Vec<Profile>) -> Snapshot {
    modems.sort_by_key(|m| (m.state != LinkState::Connected, m.name.to_lowercase()));
    modems.truncate(MAX_MODEMS);
    profiles.sort_by_key(|p| (p.gsm.name.to_lowercase(), p.path.clone()));
    Snapshot { modems, profiles }
}

/// A text that is safe to show: names come from modems and profiles, so control characters
/// (which could move the cursor or start an escape sequence) are replaced and the length is
/// bounded.
pub fn clean(raw: &str) -> String {
    raw.chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
