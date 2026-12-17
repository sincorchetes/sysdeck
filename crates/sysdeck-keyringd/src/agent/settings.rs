//! What NetworkManager sends, read with care: everything in it is untrusted, so names are
//! checked, and counts and lengths are bounded before anything is kept.

use std::collections::BTreeMap;

use sysdeck_core::secrets::{
    MAX_VALUE,
    fields::{self, Settings},
};
use zbus::OwnedVariant;
use zeroize::Zeroizing;

/// Longest UUID taken: a real one has 36 characters.
const MAX_UUID: usize = 64;
/// Longest name of a connection kept.
const MAX_NAME: usize = 64;
/// Most secrets kept for one setting: a VPN plugin has a few.
pub const MAX_KEPT: usize = 32;

/// The secrets of one setting, by name.
pub type Secrets = BTreeMap<String, Zeroizing<String>>;

fn text<'a>(connection: &'a Settings, section: &str, key: &str) -> Option<&'a str> {
    connection
        .get(section)?
        .get(key)
        .and_then(|value| value.downcast_ref::<&str>().ok())
}

/// The UUID of the connection, if it is one: hexadecimal digits and hyphens.
pub fn uuid_of(connection: &Settings) -> Option<String> {
    let uuid = text(connection, "connection", "uuid")?;
    let fit = (1..=MAX_UUID).contains(&uuid.len())
        && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    fit.then(|| uuid.to_ascii_lowercase())
}

/// The name of the connection, cleaned and cut.
pub fn name_of(connection: &Settings) -> String {
    text(connection, "connection", "id")
        .unwrap_or_default()
        .chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The secrets that NetworkManager hands over to be kept, for each setting this agent keeps.
/// What is empty, too long or has a name that a secret cannot have is left out.
pub fn collect(connection: &Settings) -> Vec<(String, Secrets)> {
    let mut found = Vec::new();
    for (setting, section) in connection {
        if !fields::supported(setting) {
            continue;
        }
        let mut secrets = Secrets::new();
        if setting == "vpn" {
            if let Some(held) = section.get("secrets").and_then(vpn_secrets) {
                secrets.extend(held);
            }
        } else {
            for name in fields::allowed(setting).unwrap_or_default() {
                let value = section
                    .get(*name)
                    .and_then(|value| value.downcast_ref::<&str>().ok());
                if let Some(value) = value {
                    secrets.insert((*name).to_owned(), Zeroizing::new(value.to_owned()));
                }
            }
        }
        secrets.retain(|name, value| {
            fields::well_formed(name) && !value.is_empty() && value.len() <= MAX_VALUE
        });
        if secrets.len() > MAX_KEPT {
            secrets = secrets.into_iter().take(MAX_KEPT).collect();
        }
        if !secrets.is_empty() {
            found.push((setting.clone(), secrets));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The secrets of a VPN: a map of names and values.
fn vpn_secrets(value: &OwnedVariant) -> Option<Secrets> {
    let held: std::collections::HashMap<String, String> =
        value.try_clone().ok()?.try_into().ok()?;
    Some(
        held.into_iter()
            .take(MAX_KEPT * 2)
            .map(|(name, value)| (name, Zeroizing::new(value)))
            .collect(),
    )
}

/// The text that is kept in the vault for a set of secrets.
pub fn keep(secrets: &Secrets) -> Zeroizing<String> {
    let plain: BTreeMap<&str, &str> = secrets
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Zeroizing::new(serde_json::to_string(&plain).unwrap_or_default())
}

/// What was kept, read back: nothing that is not a name and a value within the bounds.
pub fn unkeep(text: &str) -> Secrets {
    let held: BTreeMap<String, String> = serde_json::from_str(text).unwrap_or_default();
    held.into_iter()
        .filter(|(name, value)| fields::well_formed(name) && value.len() <= MAX_VALUE)
        .take(MAX_KEPT)
        .map(|(name, value)| (name, Zeroizing::new(value)))
        .collect()
}

#[cfg(test)]
mod tests;
