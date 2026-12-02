//! What a saved profile says about how it behaves that every kind of profile shares:
//! whether it connects by itself and in which order, whether the connection is metered,
//! and which hardware address is shown to the network. WiFi and wired settings are built
//! on it, so the rules are in one place.

use zbus::Variant;

use crate::netconf::{ClientError, Settings};

type Section = std::collections::HashMap<String, zbus::OwnedVariant>;

/// Lowest and highest priority of automatic connection NetworkManager accepts.
pub const PRIORITY: std::ops::RangeInclusive<i32> = -999..=999;

/// Whether the connection is paid by the amount of data, as NetworkManager understands it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metered {
    /// NetworkManager decides (a phone's hotspot is guessed to be metered).
    Unknown,
    Yes,
    No,
}

/// Which hardware address is shown to the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacMode {
    /// What the NetworkManager configuration says.
    Default,
    /// The one of the hardware.
    Permanent,
    /// The one the interface has now.
    Preserve,
    /// A new random one at each connection.
    Random,
    /// One that is random but always the same for this network.
    Stable,
    /// An address someone set by hand, kept as it is.
    Fixed(String),
}

/// Why a profile of kind `I` cannot be read or saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError<I> {
    /// The profile is not of the kind this is for.
    WrongKind,
    Invalid(I),
    /// NetworkManager's own reason, or the name of its error.
    Bus(String),
}

impl<I> From<ClientError> for ProfileError<I> {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Bus(reason) => Self::Bus(reason),
            ClientError::Edit(_) => Self::WrongKind,
        }
    }
}

/// A hardware address: six pairs of hexadecimal digits separated by colons.
pub fn is_mac(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The text of a setting of a section, if it is one.
pub fn text<'a>(settings: &'a Settings, section: &str, key: &str) -> Option<&'a str> {
    settings.get(section)?.get(key)?.downcast_ref::<&str>().ok()
}

fn owned(value: Variant<'_>) -> zbus::OwnedVariant {
    value.try_to_owned().expect("an owned value")
}

/// What the `connection` section says: automatic connection, priority and metered. What is
/// not there or out of range is the default.
pub fn read_connection(connection: &Section) -> (bool, i32, Metered) {
    let priority = connection
        .get("autoconnect-priority")
        .and_then(|v| v.downcast_ref::<i32>().ok())
        .filter(|p| PRIORITY.contains(p))
        .unwrap_or(0);
    let metered = match connection
        .get("metered")
        .and_then(|v| v.downcast_ref::<i32>().ok())
    {
        Some(1) => Metered::Yes,
        Some(2) => Metered::No,
        _ => Metered::Unknown,
    };
    let autoconnect = connection
        .get("autoconnect")
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(true);
    (autoconnect, priority, metered)
}

/// Puts automatic connection, priority and metered in the `connection` section.
pub fn write_connection(
    connection: &mut Section,
    autoconnect: bool,
    priority: i32,
    metered: Metered,
) {
    connection.insert("autoconnect".into(), owned(Variant::from(autoconnect)));
    connection.insert(
        "autoconnect-priority".into(),
        owned(Variant::from(priority)),
    );
    let metered: i32 = match metered {
        Metered::Unknown => 0,
        Metered::Yes => 1,
        Metered::No => 2,
    };
    connection.insert("metered".into(), owned(Variant::from(metered)));
}

/// The hardware address mode a section says (`cloned-mac-address`); anything that is not a
/// known word or an address is the default.
pub fn read_mac(settings: &Settings, section: &str) -> MacMode {
    match text(settings, section, "cloned-mac-address") {
        Some("permanent") => MacMode::Permanent,
        Some("preserve") => MacMode::Preserve,
        Some("random") => MacMode::Random,
        Some("stable") => MacMode::Stable,
        Some(other) if is_mac(other) => MacMode::Fixed(other.to_owned()),
        _ => MacMode::Default,
    }
}

/// Puts the hardware address mode in a section, or takes it out for the default.
pub fn write_mac(section: &mut Section, mac: &MacMode) {
    let word = match mac {
        MacMode::Default => None,
        MacMode::Permanent => Some("permanent"),
        MacMode::Preserve => Some("preserve"),
        MacMode::Random => Some("random"),
        MacMode::Stable => Some("stable"),
        MacMode::Fixed(fixed) => Some(fixed.as_str()),
    };
    match word {
        Some(word) => section.insert(
            "cloned-mac-address".into(),
            owned(Variant::from(word.to_owned())),
        ),
        None => section.remove("cloned-mac-address"),
    };
}

/// Sets or removes a setting: `None` takes it out so NetworkManager's default applies.
pub fn set(section: &mut Section, key: &str, value: Option<Variant<'_>>) {
    match value {
        Some(value) => section.insert(key.into(), owned(value)),
        None => section.remove(key),
    };
}
