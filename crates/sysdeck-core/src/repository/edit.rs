//! Changing one repository of a dnf `.repo` file that already exists: only the lines of its
//! section that have to change are touched, and every other byte stays as it was. What can be
//! changed is its name, its address and whether its index must be signed; never `gpgcheck` nor
//! its keys.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use super::{Family, Refusal, check_url};

/// Largest repository file read, and most files looked at.
const MAX_FILE: u64 = 64 * 1024;
const MAX_FILES: usize = 256;
const MAX_NAME: usize = 200;
/// Where else dnf takes an address from; `baseurl` is ignored while one of them is there.
const MIRRORS: [&str; 2] = ["metalink", "mirrorlist"];

/// What a section says of what can be changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields {
    pub name: String,
    pub baseurl: String,
    /// Whether it takes its address from a mirror list.
    pub mirrored: bool,
    pub signed_metadata: bool,
}

/// What to change: what is `None` stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub name: Option<String>,
    pub baseurl: Option<String>,
    pub signed_metadata: Option<bool>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether each new value can be written.
    pub fn check(&self) -> Result<(), Refusal> {
        if let Some(name) = &self.name {
            let plain = !name.is_empty()
                && name.chars().count() <= MAX_NAME
                && name.trim() == name
                && !name.chars().any(char::is_control);
            if !plain {
                return Err(Refusal::Name);
            }
        }
        if let Some(url) = &self.baseurl {
            check_url(url, Family::Dnf)?;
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

fn is_continuation(line: &str) -> bool {
    line.starts_with([' ', '\t']) && !line.trim().is_empty()
}

/// The lines of the section `id`, after its header, as a range over `lines`. `None` when it is
/// not there exactly once.
fn section(lines: &[&str], id: &str) -> Option<(usize, usize)> {
    let header = format!("[{id}]");
    let mut found = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim_end() == header);
    let (at, _) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let end = lines[at + 1..]
        .iter()
        .position(|l| l.starts_with('['))
        .map_or(lines.len(), |n| at + 1 + n);
    Some((at + 1, end))
}

/// What the section `id` of `text` says.
pub fn fields(text: &str, id: &str) -> Option<Fields> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (start, end) = section(&lines, id)?;
    let mut fields = Fields::default();
    for line in &lines[start..end] {
        let Some(key) = key_of(line) else {
            continue;
        };
        let value = line.split_once('=').map_or("", |(_, v)| v.trim());
        match key {
            "name" => value.clone_into(&mut fields.name),
            "baseurl" => value.clone_into(&mut fields.baseurl),
            "repo_gpgcheck" => {
                fields.signed_metadata = matches!(value, "1" | "yes" | "true" | "True");
            }
            key if MIRRORS.contains(&key) => fields.mirrored = true,
            _ => {}
        }
    }
    Some(fields)
}

/// `text` with the changes made in the section `id`. `None` when it is not there exactly once.
/// A new address comments out the mirror lists, which dnf would prefer to it.
pub fn edit(text: &str, id: &str, changes: &Changes) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (start, end) = section(&lines, id)?;
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let wanted: Vec<(&str, String)> = [
        ("name", changes.name.clone()),
        ("baseurl", changes.baseurl.clone()),
        (
            "repo_gpgcheck",
            changes.signed_metadata.map(|on| u8::from(on).to_string()),
        ),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key, value?)))
    .collect();

    let mut body = String::new();
    let mut written: Vec<&str> = vec![];
    // What the continuation lines of the last key become: dropped or commented out.
    let mut after: Option<bool> = None;
    for line in &lines[start..end] {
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
        let key = key_of(line);
        if let Some((name, value)) = wanted.iter().find(|(k, _)| key == Some(k)) {
            // The first one takes the new value; a repeated one would override it.
            if !written.contains(name) {
                body.push_str(&format!("{name}={value}{ending}"));
                written.push(name);
            }
            after = Some(false);
        } else if changes.baseurl.is_some() && key.is_some_and(|k| MIRRORS.contains(&k)) {
            body.push('#');
            body.push_str(line);
            after = Some(true);
        } else {
            body.push_str(line);
        }
    }
    // What the section did not have goes right after its header.
    let missing: String = wanted
        .iter()
        .filter(|(k, _)| !written.contains(k))
        .map(|(k, v)| format!("{k}={v}{ending}"))
        .collect();
    let mut head = lines[..start].concat();
    if !head.ends_with('\n') {
        head.push_str(ending);
    }
    Some(format!("{head}{missing}{body}{}", lines[end..].concat()))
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
