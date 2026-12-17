//! Which secrets to ask for, and how the answer is put together.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant};

/// Most secrets asked in one question.
pub const MAX_FIELDS: usize = 4;
/// Longest value taken for a secret, in bytes.
pub const MAX_VALUE: usize = 1024;
/// Most hints looked at, and longest hint kept.
const MAX_HINTS: usize = 16;
const MAX_HINT: usize = 256;
const MESSAGE: &str = "x-vpn-message:";

pub type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// What is asked when NetworkManager says nothing more: the main secret of the section.
/// Sections not listed here are not answered.
const DEFAULTS: [(&str, &[&str]); 4] = [
    ("802-11-wireless-security", &["psk"]),
    ("802-1x", &["password"]),
    ("wireguard", &["private-key"]),
    ("vpn", &["password"]),
];

/// The secrets of a section that may be asked for: a request for anything else (a path, a
/// name that is not a secret) is not taken. A VPN plugin has its own, so any well-formed
/// name goes for it.
const ALLOWED: [(&str, &[&str]); 3] = [
    (
        "802-11-wireless-security",
        &[
            "psk",
            "wep-key0",
            "wep-key1",
            "wep-key2",
            "wep-key3",
            "leap-password",
        ],
    ),
    (
        "802-1x",
        &[
            "password",
            "private-key-password",
            "phase2-private-key-password",
            "pin",
        ],
    ),
    ("wireguard", &["private-key"]),
];

/// Every secret a section may hold, for keeping what NetworkManager hands over; `None` for the
/// sections whose secrets have names of their own (a VPN plugin's).
pub fn allowed(setting: &str) -> Option<&'static [&'static str]> {
    ALLOWED
        .iter()
        .find(|(name, _)| *name == setting)
        .map(|(_, keys)| *keys)
}

/// Whether `key` is a name that a secret may have.
pub fn well_formed(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
}

/// Whether a section is one this agent answers.
pub fn supported(setting: &str) -> bool {
    DEFAULTS.iter().any(|(name, _)| *name == setting)
}

/// The names of the secrets to ask for: those the hints name (when they are fit to be
/// asked), or the main one of the section.
pub fn fields(setting: &str, hints: &[String]) -> Vec<String> {
    let allowed = ALLOWED
        .iter()
        .find(|(name, _)| *name == setting)
        .map(|(_, keys)| *keys);
    let mut asked: Vec<String> = Vec::new();
    for hint in hints.iter().take(MAX_HINTS) {
        let fit = well_formed(hint) && allowed.is_none_or(|keys| keys.contains(&hint.as_str()));
        if fit && !asked.contains(hint) && asked.len() < MAX_FIELDS {
            asked.push(hint.clone());
        }
    }
    if asked.is_empty() {
        let defaults = DEFAULTS.iter().find(|(name, _)| *name == setting);
        asked = defaults
            .map(|(_, keys)| keys.iter().map(|k| (*k).to_owned()).collect())
            .unwrap_or_default();
    }
    asked
}

/// What a VPN plugin says to the user, cleaned and bounded.
pub fn message(hints: &[String]) -> Option<String> {
    let found = hints
        .iter()
        .take(MAX_HINTS)
        .find_map(|hint| hint.strip_prefix(MESSAGE))?;
    let text: String = found
        .chars()
        .take(MAX_HINT)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    (!text.trim().is_empty()).then_some(text)
}

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

/// The answer as NetworkManager wants it: a VPN keeps its secrets together in one map
/// (`vpn.secrets`), every other section has them as properties of its own.
pub fn reply(setting: &str, keys: &[String], values: Vec<String>) -> Settings {
    let pairs = keys.iter().cloned().zip(values);
    let section: HashMap<String, OwnedVariant> = if setting == "vpn" {
        let secrets: HashMap<String, String> = pairs.collect();
        HashMap::from([("secrets".to_owned(), owned(secrets))])
    } else {
        pairs.map(|(key, value)| (key, owned(value))).collect()
    };
    HashMap::from([(setting.to_owned(), section)])
}

#[cfg(test)]
mod tests;
