//! What the panel knows about wired networking: the interfaces and how each is set up.

/// Most interfaces kept. A machine with many containers has dozens of virtual ones.
pub const MAX_LINKS: usize = 32;
/// Most addresses (and most name servers) kept per interface.
pub const MAX_ADDRESSES: usize = 4;
/// Longest name kept, in characters.
pub const MAX_NAME: usize = 64;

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
}

/// Everything about the wired interfaces at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Connected interfaces first, then by name.
    pub links: Vec<Link>,
}

/// A saved wired profile: the interface it is tied to (any, when `None`) and its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub interface: Option<String>,
    pub path: String,
}

/// Sorts into the order of the list and drops what is past the limit.
pub fn arrange(mut links: Vec<Link>) -> Vec<Link> {
    links.sort_by_key(|link| (link.state != LinkState::Connected, link.name.to_lowercase()));
    links.truncate(MAX_LINKS);
    links
}

/// The profile for an interface: one tied to its name, else one that is tied to none.
pub fn profile_for(name: &str, profiles: &[Profile]) -> Option<String> {
    let tied = |p: &&Profile| p.interface.as_deref() == Some(name);
    let loose = |p: &&Profile| p.interface.is_none();
    profiles
        .iter()
        .find(tied)
        .or_else(|| profiles.iter().find(loose))
        .map(|p| p.path.clone())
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
