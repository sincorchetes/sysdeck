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
}

/// A password. It never shows in `Debug`, so it cannot end up in a log or a panic message.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// `None` unless it is a passphrase WPA accepts.
    pub fn new(text: &str) -> Option<Self> {
        valid_passphrase(text).then(|| Self(text.to_owned()))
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
