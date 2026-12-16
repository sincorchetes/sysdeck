//! The options of a VPN that a NetworkManager plugin runs (OpenVPN, fortisslvpn,
//! strongSwan...): what its profile keeps in `vpn.data`, plus the user name.
//!
//! Each plugin has its own options, so they are edited as a list of `key = value` that this
//! code does not interpret, only bounds and checks. The secrets of the profile (`vpn.secrets`)
//! are never shown: they are read back and sent again when the profile is saved, so editing
//! an option never loses a password.
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no service
//! of ours is involved.

use std::collections::{BTreeMap, HashMap};

use zbus::{Connection, Variant};

use crate::netconf::{
    ClientError,
    client::{proxy, settings_of, with_secrets},
};

/// Most options kept for a profile; a plugin has a few dozen at most.
pub const MAX_OPTIONS: usize = 128;
/// Longest name of an option, in characters.
pub const MAX_KEY: usize = 64;
/// Longest value of an option, in characters (a certificate path, a list of routes).
pub const MAX_VALUE: usize = 1024;
/// The user name lives in the `vpn` section, beside `data`, and is listed as an option.
pub const USER_NAME: &str = "user-name";

/// One option: its name and its value.
pub type Options = Vec<(String, String)>;

/// Why a list of options cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// A name is empty, too long or has characters plugins never use.
    Key,
    /// A value is too long or has control characters.
    Value,
    TooMany,
    /// Two options have the same name.
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionsError {
    /// The profile is not a VPN of a plugin (a WireGuard one has no such options).
    NotPlugin,
    Invalid(Invalid),
    /// NetworkManager's own reason, or the name of its error.
    Bus(String),
}

impl From<ClientError> for OptionsError {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Bus(reason) => Self::Bus(reason),
            ClientError::Edit(_) => Self::NotPlugin,
        }
    }
}

/// Whether `key` is a name a plugin could use: letters, digits, `-`, `_` and `.`, and single
/// spaces between them (the keys of vpnc are `IPSec gateway` and `Xauth username`).
pub fn is_key(key: &str) -> bool {
    !key.is_empty()
        && key.chars().count() <= MAX_KEY
        && !key.starts_with(' ')
        && !key.ends_with(' ')
        && !key.contains("  ")
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

/// Whether `value` can be stored: bounded, with nothing that could act on a terminal.
pub fn is_value(value: &str) -> bool {
    value.chars().count() <= MAX_VALUE && !value.chars().any(char::is_control)
}

/// Checks the whole list before anything is sent.
pub fn validate(options: &[(String, String)]) -> Result<(), Invalid> {
    if options.len() > MAX_OPTIONS {
        return Err(Invalid::TooMany);
    }
    let mut seen = std::collections::HashSet::new();
    for (key, value) in options {
        if !is_key(key) {
            return Err(Invalid::Key);
        }
        if !is_value(value) {
            return Err(Invalid::Value);
        }
        if !seen.insert(key) {
            return Err(Invalid::Duplicate);
        }
    }
    Ok(())
}

/// The options a profile holds: the user name first, then the rest by name.
pub async fn read(connection: &Connection, profile: &str) -> Result<Options, OptionsError> {
    let proxy = proxy(connection, profile).await?;
    let settings = settings_of(&proxy).await?;
    let is_plugin = settings
        .get("connection")
        .and_then(|c| c.get("type")?.downcast_ref::<&str>().ok())
        == Some("vpn");
    let section = settings.get("vpn").filter(|_| is_plugin);
    let section = section.ok_or(OptionsError::NotPlugin)?;
    let data: BTreeMap<String, String> = section
        .get("data")
        .and_then(|v| HashMap::<String, String>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default()
        .into_iter()
        .collect();
    let user = section
        .get(USER_NAME)
        .and_then(|v| v.downcast_ref::<&str>().ok())
        .filter(|name| !name.is_empty())
        .map(|name| (USER_NAME.to_owned(), name.to_owned()));
    Ok(user
        .into_iter()
        .chain(data.into_iter().filter(|(key, _)| key != USER_NAME))
        .take(MAX_OPTIONS)
        .collect())
}

/// Saves `options` in the profile, leaving the rest of it (and its secrets) as it is.
pub async fn save(
    connection: &Connection,
    profile: &str,
    options: &[(String, String)],
) -> Result<(), OptionsError> {
    validate(options).map_err(OptionsError::Invalid)?;
    let proxy = proxy(connection, profile).await?;
    let mut settings = settings_of(&proxy).await?;
    let section = settings.get_mut("vpn").ok_or(OptionsError::NotPlugin)?;
    let data: HashMap<&str, &str> = options
        .iter()
        .filter(|(key, _)| key != USER_NAME)
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    let owned = |value: Variant<'_>| {
        value
            .try_to_owned()
            .map_err(|e| OptionsError::Bus(e.to_string()))
    };
    section.insert("data".into(), owned(Variant::from(data))?);
    match options.iter().find(|(key, _)| key == USER_NAME) {
        Some((_, name)) if !name.is_empty() => {
            section.insert(USER_NAME.into(), owned(Variant::from(name.as_str()))?);
        }
        _ => {
            section.remove(USER_NAME);
        }
    }
    let settings = with_secrets(&proxy, settings).await?;
    proxy
        .call::<_, _, ()>("Update", &(settings,))
        .await
        .map_err(|e| crate::netconf::client::bus(&e))
        .map_err(OptionsError::from)
}

#[cfg(test)]
mod tests;
