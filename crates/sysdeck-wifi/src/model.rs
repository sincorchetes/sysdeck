//! What the panel knows about WiFi: the radio, the interface and the networks in range.

/// Most networks kept. A crowded place can have hundreds of access points, and each one
/// costs memory and a line on screen, so the weakest are dropped.
pub const MAX_NETWORKS: usize = 256;
/// Longest network name kept, in characters. Names come from whoever runs the access point.
pub const MAX_NAME: usize = 64;

/// How a network protects itself, from the flags its access point announces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    Wep,
    Wpa,
    Wpa2,
    Wpa3,
    /// WPA with a login (802.1X) instead of a shared password.
    Enterprise,
    /// WPA3 with a login and the 192-bit suite (Suite B).
    Wpa3Enterprise,
    /// Opportunistic Wireless Encryption ("Enhanced Open"): encrypted, with no password.
    Owe,
}

impl Security {
    /// Whether joining needs a password or key typed by the user.
    pub fn needs_secret(self) -> bool {
        matches!(self, Self::Wep | Self::Wpa | Self::Wpa2 | Self::Wpa3)
    }
}

/// What the interface is doing, in the four ways the user needs to tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Not usable: unmanaged, or switched off.
    Unavailable,
    Disconnected,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    /// Its object path in NetworkManager, which is how it is told what to do.
    pub path: String,
    pub name: String,
    pub state: LinkState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// The access point it was read from; the strongest one when several share the name.
    pub path: String,
    pub ssid: String,
    /// Signal quality in percent.
    pub strength: u8,
    pub security: Security,
    pub frequency_mhz: u32,
    /// The network this interface is connected to.
    pub active: bool,
    /// The saved profile of NetworkManager for this name, if there is one.
    pub saved: Option<String>,
    /// The uuid of that profile when it was read: what a delete is checked against.
    pub saved_uuid: Option<String>,
}

/// A password. It never shows in `Debug`, so it cannot end up in a log or a panic message.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// `None` unless it is a secret the security accepts: a WEP key for WEP, a WPA
    /// passphrase otherwise.
    pub fn for_security(security: Security, text: &str) -> Option<Self> {
        let valid = if security == Security::Wep {
            valid_wep_key(text)
        } else {
            valid_passphrase(text)
        };
        valid.then(|| Self(text.to_owned()))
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

/// Longest passphrase WPA takes; 64 characters are a key in hexadecimal.
pub const MAX_PASSPHRASE: usize = 64;

/// What WPA accepts: 8 to 63 printable ASCII characters, or exactly 64 hexadecimal digits.
pub fn valid_passphrase(text: &str) -> bool {
    let printable = text.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
    match text.len() {
        8..=63 => printable,
        MAX_PASSPHRASE => text.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

/// What WEP accepts: 5 or 13 printable ASCII characters, or 10 or 26 hexadecimal digits
/// (a 40 or 104 bit key).
pub fn valid_wep_key(text: &str) -> bool {
    match text.len() {
        5 | 13 => text.bytes().all(|b| b.is_ascii_graphic() || b == b' '),
        10 | 26 => text.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

/// The name of the profile of the hotspot of this machine, which is how it is found again.
pub const HOTSPOT_ID: &str = "sysdeck Hotspot";

/// The band a hotspot is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotspotBand {
    /// 2.4 GHz: reaches further and every device has it.
    Ghz24,
    /// 5 GHz: faster, if the card and the country allow it.
    Ghz5,
}

/// What NetworkManager found out about reaching the internet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Connectivity {
    #[default]
    Unknown,
    /// Not connected to any network.
    None,
    /// A page must be visited first to sign in (a captive portal).
    Portal,
    /// Connected to a network that does not reach the internet.
    Limited,
    Full,
}

/// Everything about WiFi at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Whether the WiFi radio is on, as a program may set it.
    pub enabled: bool,
    /// `false` when a hardware switch has turned the radio off, which no program can undo.
    pub hardware_enabled: bool,
    /// The first WiFi interface, if there is one. A machine with several is shown by its first.
    pub interface: Option<Interface>,
    /// The networks in range, the connected one first, then the strongest.
    pub networks: Vec<Network>,
    /// Whether this machine can reach the internet, as NetworkManager checked.
    pub connectivity: Connectivity,
    /// Whether this machine is sharing its connection through a hotspot of its own.
    pub hotspot: bool,
    /// Whether the keyring of the session is there and open, so that a new password can be
    /// kept in it and not in the profile.
    pub keyring_open: bool,
}

impl Network {
    fn order(&self) -> (bool, std::cmp::Reverse<u8>, String) {
        (
            !self.active,
            std::cmp::Reverse(self.strength),
            self.ssid.to_lowercase(),
        )
    }
}

/// Keeps one entry per name (the connected one, else the strongest, as a network with
/// several access points shows up once for each), sorts them into the order they are
/// listed in and drops what is past the limit.
pub fn arrange(mut networks: Vec<Network>) -> Vec<Network> {
    networks.sort_by_key(Network::order);
    let mut seen = std::collections::HashSet::new();
    networks.retain(|network| seen.insert(network.ssid.clone()));
    networks.truncate(MAX_NETWORKS);
    networks
}

/// A name that is safe to show: access points choose their own names, so control
/// characters (which could move the cursor or start an escape sequence) are replaced and
/// the length is bounded. Bytes that are not UTF-8 are shown as `\u{fffd}`.
pub fn clean_name(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
