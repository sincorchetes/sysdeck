//! Reading `/etc/passwd` and `/etc/group`. **Documented exception to "everything goes through
//! D-Bus and systemd"** (see AGENTS.md): AccountsService says who the people are but not their
//! groups, and nothing on D-Bus does. Both files are readable by anyone, so this is read-only and
//! unprivileged, with no process spawned. Only regular files are opened, at most 1 MiB is read,
//! and a line that does not have the shape of its file is left out.
//!
//! The files are taken under a root, so the tests use a tree of their own. Users that only an
//! NSS source (LDAP, `systemd-userdb`) knows are not here.

use std::{fs::File, io::Read, path::Path};

use crate::model::{Group, MAX_GROUPS, MAX_MEMBERS, MAX_NAME, clean};

const MAX_FILE: u64 = 1024 * 1024;

/// The text of `root/path`, if it is a regular file that is read as text.
fn read(root: &Path, path: &str) -> Option<String> {
    let file = File::open(root.join(path.trim_start_matches('/'))).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The groups of `/etc/group`.
pub fn groups(root: &Path) -> Vec<Group> {
    read(root, "etc/group")
        .map(|text| parse_groups(&text))
        .unwrap_or_default()
}

/// Every user of `/etc/passwd` with the number of their main group.
pub fn main_groups(root: &Path) -> Vec<(String, u32)> {
    read(root, "etc/passwd")
        .map(|text| parse_main_groups(&text))
        .unwrap_or_default()
}

fn parse_groups(text: &str) -> Vec<Group> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next().filter(|n| name_ok(n))?;
            let _password = fields.next()?;
            let gid = fields.next()?.parse().ok()?;
            let members = fields
                .next()
                .unwrap_or_default()
                .split(',')
                .filter(|m| name_ok(m))
                .take(MAX_MEMBERS)
                .map(clean)
                .collect();
            Some(Group {
                gid,
                name: clean(name),
                members,
            })
        })
        .take(MAX_GROUPS)
        .collect()
}

fn parse_main_groups(text: &str) -> Vec<(String, u32)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(':');
            let name = fields.next().filter(|n| name_ok(n))?;
            let gid = fields.nth(2)?.parse().ok()?;
            Some((name.to_owned(), gid))
        })
        .collect()
}

/// A name as the files hold it: not empty, short, and without what would make it two things.
fn name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && !name.chars().any(|c| c.is_control() || c == ' ')
}

#[cfg(test)]
mod tests;
