//! The VPN plugins NetworkManager has, and the empty profile of one.
//!
//! A plugin announces itself with a `.name` file (`[VPN Connection]`, `name=` and `service=`)
//! in one of a few directories. NetworkManager does not publish the options a plugin takes
//! (each plugin has a graphical editor of its own for that), so a new profile starts with the
//! few options that make it a profile of that plugin, and the user fills in the rest in the
//! editor of options. Everything read from a file is bounded and checked.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant};

use crate::{
    netconf::{self, IpConfig, Settings},
    vpn_options::{self, USER_NAME},
};

/// Where plugins leave their `.name` files, in the order they are looked at.
pub const DIRECTORIES: [&str; 4] = [
    "/etc/NetworkManager/VPN",
    "/run/current-system/sw/lib/NetworkManager/VPN",
    "/usr/lib/NetworkManager/VPN",
    "/usr/lib64/NetworkManager/VPN",
];
/// Largest `.name` file taken, in bytes; they are a few hundred.
pub const MAX_FILE: u64 = 8 * 1024;
/// Most plugins listed.
pub const MAX_PLUGINS: usize = 32;
/// Longest name of a VPN or of a plugin, in characters.
pub const MAX_NAME: usize = 64;
const SERVICE_PREFIX: &str = "org.freedesktop.NetworkManager.";
const SECTION: &str = "[VPN Connection]";

/// A VPN plugin that is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// Its short name (`openvpn`).
    pub name: String,
    /// The D-Bus name of its service, which a profile keeps as `service-type`.
    pub service: String,
}

fn is_word(word: &str) -> bool {
    !word.is_empty()
        && word.chars().count() <= MAX_NAME
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// The plugin a `.name` file describes; `None` if it is not one NetworkManager would run.
pub fn parse_name_file(text: &str) -> Option<Plugin> {
    let mut in_section = false;
    let (mut name, mut service) = (None, None);
    for line in text.lines().take(64) {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == SECTION;
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "name" => name = Some(value.trim()),
                "service" => service = Some(value.trim()),
                _ => {}
            }
        }
    }
    let (name, service) = (name?, service?);
    let short = service.strip_prefix(SERVICE_PREFIX)?;
    (is_word(name) && is_word(short)).then(|| Plugin {
        name: name.to_owned(),
        service: service.to_owned(),
    })
}

/// Puts the plugins in order by name and drops repeats (the same plugin is usually linked
/// from more than one directory), keeping at most [`MAX_PLUGINS`].
pub fn arrange(mut plugins: Vec<Plugin>) -> Vec<Plugin> {
    plugins.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.service.cmp(&b.service)));
    plugins.dedup();
    plugins.truncate(MAX_PLUGINS);
    plugins
}

/// The options a new profile of the plugin starts with, when there is no profile of it to
/// learn them from. Only what is certain: the rest is the user's to fill in.
pub fn starting_options(service: &str) -> Vec<(String, String)> {
    match service.strip_prefix(SERVICE_PREFIX) {
        Some("openvpn") => vec![("connection-type".into(), "tls".into())],
        _ => vec![],
    }
}

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

/// A profile of the plugin, ready to be saved: it never connects by itself and takes its
/// IP settings from the VPN. `None` if the name or the service is not acceptable.
pub fn new_profile(name: &str, service: &str, options: &[(String, String)]) -> Option<Settings> {
    let valid_name = !name.trim().is_empty()
        && name.chars().count() <= MAX_NAME
        && !name.chars().any(char::is_control);
    let valid_service = service.strip_prefix(SERVICE_PREFIX).is_some_and(is_word);
    if !valid_name || !valid_service || vpn_options::validate(options).is_err() {
        return None;
    }
    let data: HashMap<&str, &str> = options
        .iter()
        .filter(|(key, _)| key != USER_NAME)
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    let connection = HashMap::from([
        ("id".to_owned(), owned(name.trim().to_owned())),
        ("type".to_owned(), owned("vpn".to_owned())),
        ("autoconnect".to_owned(), owned(false)),
    ]);
    let mut vpn = HashMap::from([
        ("service-type".to_owned(), owned(service.to_owned())),
        ("data".to_owned(), owned(data)),
    ]);
    if let Some((_, user)) = options.iter().find(|(key, _)| key == USER_NAME)
        && !user.is_empty()
    {
        vpn.insert(USER_NAME.to_owned(), owned(user.clone()));
    }
    let settings = Settings::from([
        ("connection".to_owned(), connection),
        ("vpn".to_owned(), vpn),
    ]);
    netconf::write_config(settings, &IpConfig::default()).ok()
}

#[cfg(test)]
mod tests;
