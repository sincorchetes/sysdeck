//! Making a VPN profile out of the file the VPN came with.
//!
//! A WireGuard `.conf` (and an OpenVPN `.ovpn`) is plain text. Reading it here, and not with
//! a program of the plugin, means nothing is spawned and nothing is trusted: the file is
//! bounded before it is read, every value is checked, and what would run commands (the
//! `PostUp` of a WireGuard file) is refused, never passed on.

use crate::netconf::Settings;

mod keyring;
mod openvpn;
mod wireguard;

/// Largest file taken, in bytes. A VPN file is a few kilobytes.
pub const MAX_FILE: usize = 64 * 1024;
/// Most lines looked at.
pub const MAX_LINES: usize = 2048;

/// A profile ready to be saved in NetworkManager, and what was left out of it.
#[derive(PartialEq)]
pub struct Imported {
    /// The name the VPN will have, from the name of the file.
    pub name: String,
    pub settings: Settings,
    /// What the file said that is not carried over (a setting NetworkManager does not have),
    /// by name, bounded and cleaned.
    pub ignored: Vec<String>,
}

impl std::fmt::Debug for Imported {
    /// Never the settings, which hold keys.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Imported")
            .field("name", &self.name)
            .field("ignored", &self.ignored)
            .finish_non_exhaustive()
    }
}

/// Why a file was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The file is larger than [`MAX_FILE`], or has more lines than [`MAX_LINES`].
    TooLarge,
    /// It is not a kind of VPN file that is read here.
    NotRecognized,
    /// What a file of this kind needs and does not have.
    Missing(&'static str),
    /// A value that is not what the setting takes, on this line.
    Bad(usize, &'static str),
    /// Something a file of this kind can have that is not read here, and so is refused.
    Unsupported(&'static str),
    /// A setting that makes the VPN run commands: it is refused.
    Forbidden(&'static str),
    /// More of something than is taken.
    TooMany(&'static str),
    /// The settings read do not make a profile that can be saved.
    Invalid,
}

/// The name for a VPN from the name of its file: letters, digits and a few signs, bounded.
pub(crate) fn name_from(stem: &str) -> String {
    let name: String = stem
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(64)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "vpn".to_owned()
    } else {
        name.to_owned()
    }
}

/// The name for a network interface from the name of the VPN: up to 15 characters of
/// letters, digits, `-`, `_` and `.`.
pub(crate) fn interface_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(15)
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "vpn0".to_owned()
    } else {
        cleaned
    }
}

/// Reads a WireGuard configuration. `stem` is the name of its file without the extension.
pub fn wireguard(stem: &str, text: &str) -> Result<Imported, ImportError> {
    wireguard::parse(stem, text)
}

/// Reads the file of a VPN, whatever kind it is. `stem` is the name of the file without
/// its extension.
pub fn import(stem: &str, text: &str) -> Result<Imported, ImportError> {
    if looks_like_wireguard(text) {
        return wireguard(stem, text);
    }
    if openvpn::looks_like_openvpn(text) {
        return openvpn::parse(stem, text);
    }
    Err(ImportError::NotRecognized)
}

/// Reads an OpenVPN configuration. `stem` is the name of its file without the extension.
pub fn openvpn(stem: &str, text: &str) -> Result<Imported, ImportError> {
    openvpn::parse(stem, text)
}

/// Whether the text looks like a WireGuard configuration.
pub fn looks_like_wireguard(text: &str) -> bool {
    text.lines()
        .take(MAX_LINES)
        .any(|line| line.trim().eq_ignore_ascii_case("[interface]"))
}

#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod tests;
