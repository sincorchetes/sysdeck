//! What the panel knows about wired networking: the interfaces and how each is set up.

/// Most interfaces kept. A machine with many containers has dozens of virtual ones.
pub const MAX_LINKS: usize = 32;
/// Most addresses (and most name servers) kept per interface.
pub const MAX_ADDRESSES: usize = 4;
/// Longest name kept, in characters.
pub const MAX_NAME: usize = 64;

/// What kind of interface it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Wired,
    /// A bond: several wired interfaces working as one.
    Bond,
}

/// What the interface is doing, in the four ways the user needs to tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Not usable: unmanaged, or without a driver.
    Unavailable,
    Disconnected,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Its object path in NetworkManager, which is how it is told what to do.
    pub path: String,
    pub name: String,
    pub state: LinkState,
    /// Whether a cable is plugged in.
    pub carrier: bool,
    pub speed_mbps: Option<u32>,
    pub mac: String,
    /// IPv4 addresses with their prefix, as `192.168.1.5/24`.
    pub addresses: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    /// IPv6 addresses with their prefix, as `fd00::5/64`.
    pub addresses6: Vec<String>,
    pub gateway6: Option<String>,
    pub dns6: Vec<String>,
    /// The saved profile NetworkManager would use for this interface.
    pub profile: Option<String>,
    pub kind: LinkKind,
    /// For a bond, the names of the interfaces in it.
    pub members: Vec<String>,
    /// For a bond, how it shares the traffic (`active-backup`, `802.3ad`...).
    pub bond_mode: Option<String>,
    /// For a wired interface that is part of a bond, the bond.
    pub master: Option<String>,
}

impl Link {
    /// A bond that is saved but has no device (it is not active): there is nothing of it
    /// but its profile, its mode and the interfaces that were put in it.
    pub fn saved_bond(name: &str, profile: &Profile, members: Vec<String>) -> Self {
        Self {
            path: String::new(),
            name: name.to_owned(),
            state: LinkState::Disconnected,
            carrier: false,
            speed_mbps: None,
            mac: String::new(),
            addresses: vec![],
            gateway: None,
            dns: vec![],
            addresses6: vec![],
            gateway6: None,
            dns6: vec![],
            profile: Some(profile.path.clone()),
            kind: LinkKind::Bond,
            members,
            bond_mode: profile.bond_mode.clone(),
            master: None,
        }
    }
}

/// A wired interface that can go into a bond: its name and where NetworkManager has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub path: String,
}

/// Everything about the wired interfaces at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Connected interfaces first, then by name.
    pub links: Vec<Link>,
}

/// What a saved profile is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    Wired,
    Bond,
}

/// A saved wired or bond profile: the interface it is tied to (any, when `None`), its path,
/// and, when it belongs to a bond, which one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub kind: ProfileKind,
    pub interface: Option<String>,
    pub path: String,
    /// The bond this profile makes its interface a member of.
    pub master: Option<String>,
    /// For a bond profile, its mode.
    pub bond_mode: Option<String>,
    /// The uuid of the profile when it was read: what a delete is checked against.
    pub uuid: Option<String>,
}

/// Sorts into the order of the list and drops what is past the limit.
pub fn arrange(mut links: Vec<Link>) -> Vec<Link> {
    links.sort_by_key(|link| (link.state != LinkState::Connected, link.name.to_lowercase()));
    links.truncate(MAX_LINKS);
    links
}

fn kind_of(link: LinkKind) -> ProfileKind {
    match link {
        LinkKind::Wired => ProfileKind::Wired,
        LinkKind::Bond => ProfileKind::Bond,
    }
}

/// The profile that holds the settings of an interface: one of its kind tied to its name
/// (or, for a wired one, tied to none) that does not make it a member of a bond, whose
/// settings are the bond's.
pub fn profile_for(name: &str, kind: LinkKind, profiles: &[Profile]) -> Option<String> {
    let own = |p: &&Profile| p.kind == kind_of(kind) && p.master.is_none();
    let tied = |p: &&Profile| p.interface.as_deref() == Some(name);
    let loose = |p: &&Profile| p.interface.is_none() && kind == LinkKind::Wired;
    profiles
        .iter()
        .filter(own)
        .find(tied)
        .or_else(|| profiles.iter().filter(own).find(loose))
        .map(|p| p.path.clone())
}

/// The bond an interface belongs to, by a profile that makes it a member.
pub fn master_of(name: &str, profiles: &[Profile]) -> Option<String> {
    profiles
        .iter()
        .filter(|p| p.kind == ProfileKind::Wired)
        .find(|p| p.interface.as_deref() == Some(name) && p.master.is_some())
        .and_then(|p| p.master.clone())
}

/// The mode a bond was made with, from its profile.
pub fn mode_of(name: &str, profiles: &[Profile]) -> Option<String> {
    profiles
        .iter()
        .find(|p| p.kind == ProfileKind::Bond && p.interface.as_deref() == Some(name))
        .and_then(|p| p.bond_mode.clone())
}

/// A text that is safe to show: control characters (which could move the cursor or start
/// an escape sequence) are replaced and the length is bounded.
pub fn clean(raw: &str) -> String {
    raw.chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
