//! A session from the text of a desktop entry. The text is read as untrusted: how long things are
//! is bounded, and what is not understood leaves the entry out and never fails.

use super::Session;
use crate::protocol::valid_session_id;

const MAX_NAME: usize = 64;
/// The most words a command has, and the longest of them.
const MAX_WORDS: usize = 32;
const MAX_WORD: usize = 1024;
const MAX_DESKTOPS: usize = 8;

/// A session from the text of a desktop entry, if it is one that can be offered. `runs` says
/// whether a program can be started, for `TryExec`. An `id` that cannot name a session (see
/// [`valid_session_id`]) is left out.
pub fn parse(id: &str, text: &str, locale: &str, runs: &dyn Fn(&str) -> bool) -> Option<Session> {
    if !valid_session_id(id) {
        return None;
    }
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
                if let Some(slot) = key
                    .strip_prefix("Name[")
                    .and_then(|k| k.strip_suffix(']'))
                    .and_then(|l| wanted.iter().position(|w| w == l))
                    .and_then(|at| translated.get_mut(at))
                {
                    *slot = Some(value.to_owned());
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
