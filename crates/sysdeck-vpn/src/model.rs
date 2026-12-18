//! What the panel knows about VPNs: the saved profiles and whether each is connected.

/// Most VPN profiles kept.
pub const MAX_VPNS: usize = 128;
/// Longest name kept, in characters. Names come from the profiles, which anyone who can
/// save one chooses.
pub const MAX_NAME: usize = 64;
/// Most addresses kept for one VPN.
pub const MAX_ADDRESSES: usize = 4;

/// What kind of VPN a profile is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    OpenVpn,
    /// NetworkManager's own WireGuard support.
    WireGuard,
    /// A VPN of another plugin (`strongswan`, `openconnect`...), by the name of the plugin.
    Other(String),
}

/// What the VPN is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpnState {
    Inactive,
    Connecting,
    Connected,
    Disconnecting,
}

impl VpnState {
    /// Up, or on its way up.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Connected | Self::Connecting)
    }
}

/// What the icon of the bar needs, when a VPN is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// Whether any VPN is up or coming up.
    pub up: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vpn {
    /// The saved profile, which is how it is told what to do.
    pub profile: String,
    pub name: String,
    pub kind: Kind,
    pub state: VpnState,
    /// The connection that is up, which is what is taken down to disconnect.
    pub active: Option<String>,
    /// The addresses it has inside the VPN's network, with their prefix; empty while it
    /// is not up.
    pub addresses: Vec<String>,
    /// The uuid of the profile when it was read: what a delete is checked against.
    pub uuid: Option<String>,
}

/// A VPN the user is being asked about: where it is and who it is. The path can be handed out
/// again to another profile, the uuid cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub profile: String,
    pub uuid: String,
}

impl Pinned {
    /// `None` for a VPN that has no uuid to be pinned by.
    pub fn of(vpn: &Vpn) -> Option<Self> {
        Some(Self {
            profile: vpn.profile.clone(),
            uuid: vpn.uuid.clone()?,
        })
    }

    pub fn is(&self, vpn: &Vpn) -> bool {
        vpn.profile == self.profile && vpn.uuid.as_deref() == Some(self.uuid.as_str())
    }
}

/// Everything about VPNs at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Connected ones first, then the ones that are changing, then by name.
    pub vpns: Vec<Vpn>,
    /// Whether the keyring of the session is there and open, so that the password of a new VPN
    /// can be left to it.
    pub keyring_open: bool,
}

/// Sorts into the order of the list and drops what is past the limit.
pub fn arrange(mut vpns: Vec<Vpn>) -> Vec<Vpn> {
    let rank = |state: VpnState| match state {
        VpnState::Connected => 0,
        VpnState::Connecting | VpnState::Disconnecting => 1,
        VpnState::Inactive => 2,
    };
    vpns.sort_by_key(|vpn| {
        (
            rank(vpn.state),
            vpn.name.to_lowercase(),
            vpn.profile.clone(),
        )
    });
    vpns.truncate(MAX_VPNS);
    vpns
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
