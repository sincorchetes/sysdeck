//! The sessions the login screen offers: the desktop entries of `wayland-sessions`.
//!
//! The files are read as untrusted: how many, how long and what is in them is bounded, and an
//! entry that is not understood is left out, never a failure. X11 sessions (`xsessions`) are not
//! offered: greetd starts a command, and nothing of ours starts an X server for it.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// The longest desktop entry read, in bytes.
const MAX_FILE: u64 = 16 * 1024;
/// The most files looked at in a folder, and the most sessions offered.
const MAX_FILES: usize = 128;
const MAX_SESSIONS: usize = 64;
const MAX_NAME: usize = 64;
/// The most words a command has, and the longest of them.
const MAX_WORDS: usize = 32;
const MAX_WORD: usize = 1024;
const MAX_DESKTOPS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The name of the file without `.desktop`.
    pub id: String,
    /// What the user reads, in the language asked for when the entry has it.
    pub name: String,
    pub command: Vec<String>,
    /// `DesktopNames`, which programs read as `XDG_CURRENT_DESKTOP`.
    pub desktops: Vec<String>,
}

impl Session {
    /// What greetd is told about the environment of the session.
    pub fn env(&self) -> Vec<String> {
        let mut env = vec![
            "XDG_SESSION_TYPE=wayland".to_owned(),
            format!("XDG_SESSION_DESKTOP={}", self.id),
        ];
        if !self.desktops.is_empty() {
            env.push(format!("XDG_CURRENT_DESKTOP={}", self.desktops.join(":")));
        }
        env
    }
}

/// Where the sessions are by default: the data folders the system names and the one of NixOS.
pub fn default_dirs() -> Vec<PathBuf> {
    let data = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    data.split(':')
        .chain(["/run/current-system/sw/share"])
        .filter(|dir| dir.starts_with('/'))
        .map(|dir| Path::new(dir).join("wayland-sessions"))
        .collect()
}

/// The sessions in `dirs`, by name. When two folders have one of the same file name the first
/// wins, as it does for the system's data folders.
pub fn discover(dirs: &[PathBuf], locale: &str) -> Vec<Session> {
    let mut found: Vec<Session> = vec![];
    for dir in dirs {
        for session in in_dir(dir, locale) {
            if found.len() < MAX_SESSIONS && !found.iter().any(|s| s.id == session.id) {
                found.push(session);
            }
        }
    }
    found.sort_by_key(|s| s.name.to_lowercase());
    found
}

fn in_dir(dir: &Path, locale: &str) -> Vec<Session> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "desktop"))
        .collect();
    paths.sort();
    paths
        .iter()
        .take(MAX_FILES)
        .filter_map(|path| {
            let id = path.file_stem()?.to_str()?;
            let file = fs::File::open(path).ok()?;
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::Read::take(file, MAX_FILE), &mut text)
                .ok()?;
            parse(id, &text, locale, &runs)
        })
        .collect()
}

/// Whether `program` can be started: a path to a file, or a name found in `$PATH`.
fn runs(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// A session from the text of a desktop entry, if it is one that can be offered. `runs` says
/// whether a program can be started, for `TryExec`.
pub fn parse(id: &str, text: &str, locale: &str, runs: &dyn Fn(&str) -> bool) -> Option<Session> {
    let wanted = locale_names(locale);
    let mut in_entry = false;
    let (mut exec, mut try_exec, mut plain, mut desktops) = (None, None, None, vec![]);
    let mut translated: Vec<Option<String>> = vec![None; wanted.len()];
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_entry) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Exec" => exec = Some(value.to_owned()),
            "TryExec" => try_exec = Some(value.to_owned()),
            "Name" => plain = Some(value.to_owned()),
            "DesktopNames" => desktops = desktop_names(value),
            "Hidden" | "NoDisplay" if value == "true" => return None,
            _ => {
                if let Some(at) = key
                    .strip_prefix("Name[")
                    .and_then(|k| k.strip_suffix(']'))
                    .and_then(|l| wanted.iter().position(|w| w == l))
                {
                    translated[at] = Some(value.to_owned());
                }
            }
        }
    }
    if try_exec.is_some_and(|program| !runs(&program)) {
        return None;
    }
    let command = split_exec(&exec?)?;
    let name = translated.into_iter().flatten().next().or(plain)?;
    Some(Session {
        id: id.to_owned(),
        name: clean(&name).unwrap_or_else(|| id.to_owned()),
        command,
        desktops,
    })
}

/// The ways the entry may name the language, most exact first: `es_ES.UTF-8` is `es_ES`, `es`.
fn locale_names(locale: &str) -> Vec<String> {
    let base = locale.split(['.', '@']).next().unwrap_or_default();
    let language = base.split('_').next().unwrap_or_default();
    let mut names = vec![];
    for name in [base, language] {
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// A name for the screen: no control characters (an escape sequence is not a name) and short.
fn clean(text: &str) -> Option<String> {
    let name: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    (!name.trim().is_empty()).then_some(name)
}

fn desktop_names(value: &str) -> Vec<String> {
    value
        .split(';')
        .filter(|name| {
            !name.is_empty()
                && name.len() <= 32
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
        .take(MAX_DESKTOPS)
        .map(str::to_owned)
        .collect()
}

/// The words of an `Exec` line as the desktop entry specification reads them: separated by
/// spaces, a double quote groups words and a backslash inside one makes the next character
/// itself. A field code (`%f`) has no meaning for a session and is dropped. Not understood
/// (a quote left open, too many or too long words, nothing): `None`.
fn split_exec(line: &str) -> Option<Vec<String>> {
    let (mut words, mut word) = (vec![], None::<String>);
    let (mut quoted, mut chars) = (false, line.chars());
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_with(String::new);
            }
            '\\' if quoted => word.get_or_insert_with(String::new).push(chars.next()?),
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    if quoted {
        return None;
    }
    words.extend(word);
    let words: Vec<String> = words
        .into_iter()
        .filter(|w| !is_field_code(w))
        .map(|w| w.replace("%%", "%"))
        .collect();
    let fits = words.len() <= MAX_WORDS && words.iter().all(|w| w.len() <= MAX_WORD);
    (fits && !words.is_empty()).then_some(words)
}

fn is_field_code(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next() == Some('%')
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next().is_none()
}

#[cfg(test)]
mod tests;
