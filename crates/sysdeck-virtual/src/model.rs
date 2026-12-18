//! What the panel knows about virtual interfaces: the bridges and VLANs, and the
//! interfaces they can be made of.

/// Most interfaces kept. A machine with many containers has dozens of virtual ones.
pub const MAX_LINKS: usize = 32;
/// Most addresses (and most name servers) kept per interface.
pub const MAX_ADDRESSES: usize = 4;
/// Longest name kept, in characters.
pub const MAX_NAME: usize = 64;

/// What kind of virtual interface it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Several interfaces joined as if on one switch.
    Bridge,
    /// A virtual network on top of another interface, told apart by an id in each frame.
    Vlan,
    /// A connection that logs in over an Ethernet interface (DSL, fibre of some operators).
    Pppoe,
    /// A tunnel of the kind GRE, which carries any packet inside another.
    Gre,
    /// A tunnel of the kind IPIP, which carries IPv4 packets inside IPv4 ones.
    Ipip,
    /// A virtual network carried over UDP, told apart by a 24 bit id.
    Vxlan,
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
    /// Its object path in NetworkManager, which is how it is told what to do. Empty for a
    /// saved one that has no device because it is not active.
    pub path: String,
    pub name: String,
    pub kind: Kind,
    pub state: LinkState,
    pub mac: String,
    /// IPv4 addresses with their prefix, as `192.168.1.5/24`.
    pub addresses: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
    /// IPv6 addresses with their prefix, as `fd00::5/64`.
    pub addresses6: Vec<String>,
    pub gateway6: Option<String>,
    pub dns6: Vec<String>,
    /// The saved profile of this interface.
    pub profile: Option<String>,
    /// For a bridge, the names of the interfaces in it.
    pub members: Vec<String>,
    /// For a VLAN, the interface it is on.
    pub parent: Option<String>,
    /// For a VLAN, its id.
    pub vlan_id: Option<u32>,
    /// For a PPPoE connection, the user it logs in as.
    pub user: String,
    /// For a tunnel, the address it starts from (empty when it takes the one the route to the
    /// other end would).
    pub local: String,
    /// For a tunnel, the other end; for a VXLAN, the other end or the group it joins.
    pub remote: String,
}

impl Link {
    /// A link with nothing known of it but its name and kind.
    pub fn new(path: &str, name: &str, kind: Kind) -> Self {
        Self {
            path: path.to_owned(),
            name: name.to_owned(),
            kind,
            state: LinkState::Disconnected,
            mac: String::new(),
            addresses: vec![],
            gateway: None,
            dns: vec![],
            addresses6: vec![],
            gateway6: None,
            dns6: vec![],
            profile: None,
            members: vec![],
            parent: None,
            vlan_id: None,
            user: String::new(),
            local: String::new(),
            remote: String::new(),
        }
    }
}

/// An interface a bridge or a VLAN can be made of: its name and where NetworkManager has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub path: String,
}

/// What an interface is, for what it can be used as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Wired,
    Bond,
    Bridge,
}

/// An interface that exists and can be used to make others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub member: Member,
    pub base: Base,
    /// Already part of a bridge or a bond, so it cannot be put in another.
    pub taken: bool,
}

/// Everything about the virtual interfaces at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Connected interfaces first, then by name.
    pub links: Vec<Link>,
    /// The interfaces that exist, to make new ones of.
    pub candidates: Vec<Candidate>,
}

/// A saved bridge or VLAN profile: what it is, the interface it is tied to and, for a
/// VLAN, what it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub kind: Kind,
    pub path: String,
    pub interface: String,
    pub parent: Option<String>,
    pub vlan_id: Option<u32>,
    /// For a PPPoE connection, the user it logs in as.
    pub user: String,
    /// For a tunnel, the address it starts from (empty when it takes the one the route to the
    /// other end would).
    pub local: String,
    /// For a tunnel, the other end; for a VXLAN, the other end or the group it joins.
    pub remote: String,
    /// The uuid of the profile when it was read: what a delete is checked against.
    pub uuid: Option<String>,
}

/// A saved profile that makes an interface a member of a bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberProfile {
    pub path: String,
    pub interface: Option<String>,
    pub master: String,
    /// The uuid of the profile when it was read: what a delete is checked against.
    pub uuid: Option<String>,
}

/// The kinds of tunnel that can be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tunnel {
    Gre,
    Ipip,
    Vxlan,
}

impl Tunnel {
    pub const ALL: [Self; 3] = [Self::Gre, Self::Ipip, Self::Vxlan];
}
/// A password. It never shows in `Debug`, so it cannot end up in a log or a panic message.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}
/// Sorts into the order of the list and drops what is past the limit.
pub fn arrange(mut links: Vec<Link>) -> Vec<Link> {
    links.sort_by_key(|link| (link.state != LinkState::Connected, link.name.to_lowercase()));
    links.truncate(MAX_LINKS);
    links
}

/// A text that is safe to show: names come from profiles and devices, so control
/// characters (which could move the cursor or start an escape sequence) are replaced and
/// the length is bounded.
pub fn clean(raw: &str) -> String {
    raw.chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
