//! What the panel shows, in its own terms. Everything that comes from the bus is untrusted and
//! is cleaned and bounded on the way in.

/// The longest text taken from the bus.
pub const MAX_TEXT: usize = 120;
/// Most time zones kept: the database has a few hundred.
pub const MAX_ZONES: usize = 1500;
/// Most variables of the language taken.
pub const MAX_VARIABLES: usize = 16;

/// A text from the bus: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The name of the machine and what it is (`hostnamed`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Host {
    /// The name the kernel has now.
    pub hostname: String,
    /// The name in `/etc/hostname`, empty when there is none.
    pub static_name: String,
    pub pretty: String,
    pub chassis: String,
    pub os: String,
    pub kernel: String,
}

/// The clock (`timedated`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Time {
    pub zone: String,
    /// Microseconds since the epoch.
    pub usec: u64,
    pub ntp: bool,
    /// Whether this machine has a time service that can be switched on.
    pub can_ntp: bool,
    pub synchronized: bool,
    pub local_rtc: bool,
}

/// The language and the keyboard (`localed`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locale {
    /// `LANG`, empty when none is set.
    pub lang: String,
    /// Every `NAME=value` that is set, so that changing `LANG` keeps the rest.
    pub variables: Vec<String>,
    pub keymap: String,
    pub x11_layout: String,
}

/// Everything, read at once. A service that did not answer is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub host: Option<Host>,
    pub time: Option<Time>,
    pub locale: Option<Locale>,
    /// The names of the time zones this machine knows, to check what is typed against.
    pub zones: Vec<String>,
    /// The configuration is declarative (NixOS): what lasts is chosen there.
    pub declarative: bool,
}

/// A `NAME=value` of the language, if it is one: a name of the usual kind and a short value.
pub fn variable(entry: &str) -> Option<String> {
    let (name, value) = entry.split_once('=')?;
    let name_ok = name == "LANG"
        || name.strip_prefix("LC_").is_some_and(|rest| {
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_uppercase() || c == '_')
        })
        || name == "LANGUAGE";
    let value_ok = value.len() <= 120 && !value.chars().any(char::is_control);
    (name_ok && value_ok).then(|| entry.to_owned())
}

#[cfg(test)]
mod tests;
