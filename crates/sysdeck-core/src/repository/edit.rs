//! Changing one repository of a dnf `.repo` file that already exists: its section is shown as it
//! is, key by key, only the lines that have to change are touched, and every other byte stays as
//! it was. The keys that decide what is trusted ([`LOCKED`]) are never changed.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use super::{Family, Refusal, check_url, only};

/// Largest repository file read, and most files looked at.
const MAX_FILE: u64 = 64 * 1024;
const MAX_FILES: usize = 256;
const MAX_KEY: usize = 40;
const MAX_VALUE: usize = 500;
/// Most keys changed at once.
pub const MAX_CHANGES: usize = 32;

/// What decides which packages are trusted: shown, never changed. The check of signatures and
/// its keys, the authority that vouches for a key, and what the address of the repository is
/// verified against (whether its certificate is checked, against which authorities, and the
/// certificate that this machine shows).
pub const LOCKED: [&str; 8] = [
    "gpgcheck",
    "pkg_gpgcheck",
    "gpgkey",
    "gpgcakey",
    "sslverify",
    "sslcacert",
    "sslclientcert",
    "sslclientkey",
];
/// The keys that can be added to a section that does not have them.
const ADDABLE: [&str; 2] = ["baseurl", "repo_gpgcheck"];
/// The keys whose value is an address.
const ADDRESSES: [&str; 3] = ["baseurl", "metalink", "mirrorlist"];
/// Where else dnf takes an address from; `baseurl` is ignored while one of them is there.
pub const MIRRORS: [&str; 2] = ["metalink", "mirrorlist"];

/// What a section says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    /// Each key and its value, in order. A key written twice has the value dnf takes, the last.
    pub entries: Vec<(String, String)>,
    /// The address a commented line offers, if one does.
    pub commented_baseurl: Option<String>,
}

impl Section {
    pub fn value(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// New values by key. An empty value comments the line out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes(pub Vec<(String, String)>);

/// A change that cannot be written, and the key it was for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub key: String,
    pub why: Refusal,
}

/// An address of a repository or of its mirrors, which may carry a query.
fn check_address(url: &str) -> Result<(), Refusal> {
    let (head, query) = url.split_once('?').unwrap_or((url, ""));
    check_url(head, Family::Dnf)?;
    if url.len() <= MAX_VALUE && only(query, "-._~=&$%+") {
        Ok(())
    } else {
        Err(Refusal::Url)
    }
}

fn check_one(key: &str, value: &str) -> Result<(), Refusal> {
    let named = !key.is_empty()
        && key.len() <= MAX_KEY
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !named || LOCKED.contains(&key) {
        return Err(Refusal::Key);
    }
    let one_line = value.chars().count() <= MAX_VALUE
        && value.trim() == value
        && !value.chars().any(char::is_control);
    if !one_line || (key == "name" && value.is_empty()) {
        return Err(Refusal::Value);
    }
    if ADDRESSES.contains(&key) && !value.is_empty() {
        check_address(value)?;
    }
    Ok(())
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether each new value can be written.
    pub fn check(&self) -> Result<(), Refused> {
        let refused = |key: &str, why| Refused {
            key: key.to_owned(),
            why,
        };
        if self.0.len() > MAX_CHANGES {
            return Err(refused("", Refusal::Key));
        }
        for (at, (key, value)) in self.0.iter().enumerate() {
            check_one(key, value).map_err(|why| refused(key, why))?;
            if self.0.iter().take(at).any(|(k, _)| k == key) {
                return Err(refused(key, Refusal::Key));
            }
        }
        Ok(())
    }
}

/// The key of a `key=value` line. Comments and continuation lines have none.
fn key_of(line: &str) -> Option<&str> {
    if line.starts_with([' ', '\t', '#', ';', '[']) {
        return None;
    }
    line.split_once('=').map(|(key, _)| key.trim_end())
}

fn value_of(line: &str) -> &str {
    line.split_once('=').map_or("", |(_, v)| v.trim())
}

fn is_continuation(line: &str) -> bool {
    line.starts_with([' ', '\t']) && !line.trim().is_empty()
}

/// The lines of the section `id`, after its header, as a range over `lines`. `None` when it is
/// not there exactly once.
fn bounds(lines: &[&str], id: &str) -> Option<(usize, usize)> {
    let header = format!("[{id}]");
    let mut found = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim_end() == header);
    let (at, _) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let start = at.saturating_add(1);
    let end = lines
        .iter()
        .skip(start)
        .position(|l| l.starts_with('['))
        .map_or(lines.len(), |n| start.saturating_add(n));
    Some((start, end))
}

/// What the section `id` of `text` says.
pub fn read(text: &str, id: &str) -> Option<Section> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (start, end) = bounds(&lines, id)?;
    let mut section = Section::default();
    // The entry that a continuation line goes on with.
    let mut last: Option<usize> = None;
    for line in lines.get(start..end)? {
        if is_continuation(line)
            && let Some(at) = last
        {
            if let Some((_, value)) = section.entries.get_mut(at) {
                value.push(' ');
                value.push_str(line.trim());
            }
            continue;
        }
        last = None;
        if let Some(key) = key_of(line) {
            let at = match section.entries.iter().position(|(k, _)| k == key) {
                Some(at) => at,
                None => {
                    section.entries.push((key.to_owned(), String::new()));
                    section.entries.len().saturating_sub(1)
                }
            };
            if let Some((_, value)) = section.entries.get_mut(at) {
                value_of(line).clone_into(value);
            }
            last = Some(at);
        } else if let Some(comment) = line.strip_prefix('#')
            && key_of(comment.trim_start()) == Some("baseurl")
        {
            section.commented_baseurl = Some(value_of(comment).to_owned());
        }
    }
    Some(section)
}

/// `text` with the changes made in the section `id`. `None` when it is not there exactly once,
/// or a change names a key that is not there and cannot be added.
pub fn edit(text: &str, id: &str, changes: &Changes) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (start, end) = bounds(&lines, id)?;
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };

    let mut body = String::new();
    let mut found: Vec<&str> = vec![];
    // What the continuation lines of the last key become: dropped or commented out.
    let mut after: Option<bool> = None;
    for line in lines.get(start..end)? {
        if is_continuation(line)
            && let Some(comment) = after
        {
            if comment {
                body.push('#');
                body.push_str(line);
            }
            continue;
        }
        after = None;
        let change = key_of(line).and_then(|key| changes.0.iter().find(|(k, _)| k == key));
        match change {
            Some((key, value)) if value.is_empty() => {
                body.push('#');
                body.push_str(line);
                found.push(key);
                after = Some(true);
            }
            Some((key, value)) => {
                // The first one takes the new value; a repeated one would override it.
                if !found.contains(&key.as_str()) {
                    body.push_str(&format!("{key}={value}{ending}"));
                    found.push(key);
                }
                after = Some(false);
            }
            None => body.push_str(line),
        }
    }
    // What the section did not have goes right after its header.
    let mut missing = String::new();
    for (key, value) in &changes.0 {
        if !found.contains(&key.as_str()) && !value.is_empty() {
            if !ADDABLE.contains(&key.as_str()) {
                return None;
            }
            missing.push_str(&format!("{key}={value}{ending}"));
        }
    }
    let mut head = lines.get(..start)?.concat();
    if !head.ends_with('\n') {
        head.push_str(ending);
    }
    Some(format!(
        "{head}{missing}{body}{}",
        lines.get(end..)?.concat()
    ))
}

/// The one `.repo` file in `folder` that has the repository `id`, and its text. Only regular
/// files are read (not links), no larger than a repository file is.
pub fn find(folder: &Path, id: &str) -> Option<(PathBuf, String)> {
    let mut found = None;
    for entry in fs::read_dir(folder).ok()?.flatten().take(MAX_FILES) {
        let path = entry.path();
        let regular = entry.file_type().is_ok_and(|t| t.is_file());
        if !regular || path.extension().is_none_or(|e| e != "repo") {
            continue;
        }
        let mut text = String::new();
        let read =
            fs::File::open(&path).and_then(|f| f.take(MAX_FILE + 1).read_to_string(&mut text));
        if read.is_err() || text.len() as u64 > MAX_FILE {
            continue;
        }
        if text.lines().any(|l| l.trim_end() == format!("[{id}]")) {
            // In two files: which one counts is not for sysdeck to guess.
            if found.replace((path, text)).is_some() {
                return None;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
