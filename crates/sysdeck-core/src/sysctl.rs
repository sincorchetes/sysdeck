//! Kernel settings as `sysctl.d` files hold them. The panel, `sysdeck-sysctld` and the saved
//! profiles all go through this, so only what [`keys`] allows is ever written for systemd.

use std::collections::BTreeMap;

pub mod keys;
pub mod profiles;

/// The file `sysdeck-sysctld` writes and `systemd-sysctl` applies.
pub const FILE_NAME: &str = "90-sysdeck.conf";
pub const FILE_PATH: &str = "/etc/sysctl.d/90-sysdeck.conf";
/// Largest file read or imported.
pub const MAX_FILE: usize = 16 * 1024;
pub const MAX_ENTRIES: usize = 128;
const MAX_NAME: usize = 32;
const HEADER: &str = "# profile: ";

/// Settings by key, each allowed and written the one way.
pub type Settings = BTreeMap<String, String>;

/// Whether a profile may be called this: it is also the name of its file.
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// One `key = value` line of a `sysctl.d` file, with the key written with dots. A leading `-`
/// (ignore errors) is dropped. `None` for a comment or an empty line.
pub fn split_line(line: &str) -> Option<(String, &str)> {
    let line = line.trim();
    if line.starts_with(['#', ';']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim().trim_start_matches('-').replace('/', ".");
    Some((key, value.trim()))
}

/// Takes one setting, if the key is allowed and takes the value.
pub fn insert(settings: &mut Settings, key: &str, value: &str) -> bool {
    let accepted = keys::rule(key).and_then(|rule| rule.accept(value));
    let room = settings.len() < MAX_ENTRIES || settings.contains_key(key);
    match accepted {
        Some(value) if room => {
            settings.insert(key.to_owned(), value);
            true
        }
        _ => false,
    }
}

/// What was read from a file: what may be used, and the keys that were left out.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub settings: Settings,
    pub left_out: Vec<String>,
}

pub fn parse(text: &str) -> Parsed {
    let mut parsed = Parsed::default();
    for (key, value) in text.lines().filter_map(split_line) {
        if !insert(&mut parsed.settings, &key, value) && parsed.left_out.len() < MAX_ENTRIES {
            let shown = key.chars().filter(|c| !c.is_control()).take(64);
            parsed.left_out.push(shown.collect());
        }
    }
    parsed
}

/// A profile that comes with sysdeck.
pub fn builtin(name: &str) -> Option<Settings> {
    let (_, entries) = profiles::BUILTIN.iter().find(|(n, _)| *n == name)?;
    let mut settings = Settings::new();
    for (key, value) in *entries {
        insert(&mut settings, key, value);
    }
    Some(settings)
}

/// The text of a file. Every key is written with `-`, so one the kernel does not have (a module
/// that is not loaded) is not an error.
pub fn render(profile: &str, settings: &Settings) -> String {
    let mut text =
        format!("# Written by sysdeck. Changes made here are replaced.\n{HEADER}{profile}\n");
    for (key, value) in settings {
        text.push_str(&format!("-{key} = {value}\n"));
    }
    text
}

/// The profile a file written by [`render`] says it holds.
pub fn profile_of(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|l| l.strip_prefix(HEADER))
        .filter(|n| is_name(n))
}

#[cfg(test)]
mod tests;
