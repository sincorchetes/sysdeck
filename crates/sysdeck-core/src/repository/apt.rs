//! apt's repositories, as the files that are there say them: `sources.list` and
//! `sources.list.d`, in both formats. One repository is one entry: a line of a `.list` file or a
//! stanza of a `.sources` file. An entry is named by its file and its exact text, so what is
//! changed or deleted is what the user saw. Only the fields of [`EDITABLE`] are ever changed:
//! whatever else an entry says, and above all what decides trust, stays as it is.

use super::{
    Family, Refusal, check_url,
    edit::{Changes, MAX_CHANGES, Refused, Section},
    word,
};

mod files;
mod parse;

pub use files::{Entry, find, format_of, scan};
pub use parse::{Block, blocks, replace, value};
use parse::{continues, field, parse_line};

/// The fields that can be changed.
pub const EDITABLE: [&str; 8] = [
    "Types",
    "URIs",
    "Suites",
    "Components",
    "Architectures",
    "Languages",
    "Enabled",
    "X-Repolib-Name",
];
/// What a stanza that does not have it can be given.
const ADDABLE: [&str; 3] = ["Components", "Architectures", "Enabled"];
/// What every entry needs: apt refuses all its sources when one lacks them.
const NEEDED: [&str; 3] = ["Types", "URIs", "Suites"];
const MAX_VALUE: usize = 500;

pub fn editable(key: &str) -> bool {
    EDITABLE.iter().any(|k| k.eq_ignore_ascii_case(key))
}

fn check_value(key: &str, value: &str) -> Result<(), Refusal> {
    let one_line = value.chars().count() <= MAX_VALUE
        && value.trim() == value
        && !value.chars().any(char::is_control);
    if !one_line {
        return Err(Refusal::Value);
    }
    let words: Vec<&str> = value.split_whitespace().collect();
    if words.is_empty() && NEEDED.iter().any(|k| k.eq_ignore_ascii_case(key)) {
        return Err(Refusal::Value);
    }
    let all =
        |good: &dyn Fn(&str) -> bool, why| words.iter().all(|w| good(w)).then_some(()).ok_or(why);
    match key.to_ascii_lowercase().as_str() {
        "types" => all(&|w| w == "deb" || w == "deb-src", Refusal::Value),
        "uris" => words.iter().try_for_each(|w| check_url(w, Family::Apt)),
        "suites" => all(&|w| word(w, ".-_/"), Refusal::Suite),
        "components" => all(&|w| word(w, ".-_"), Refusal::Components),
        "architectures" | "languages" => all(&|w| word(w, "-_"), Refusal::Value),
        "enabled" => all(&|w| w == "yes" || w == "no", Refusal::Value),
        _ => Ok(()),
    }
}

fn check_changes(changes: &Changes) -> Result<(), Refused> {
    let refused = |key: &str, why| Refused {
        key: key.to_owned(),
        why,
    };
    if changes.0.len() > MAX_CHANGES {
        return Err(refused("", Refusal::Key));
    }
    for (at, (key, value)) in changes.0.iter().enumerate() {
        let twice = changes
            .0
            .iter()
            .take(at)
            .any(|(k, _)| k.eq_ignore_ascii_case(key));
        if !editable(key) || twice {
            return Err(refused(key, Refusal::Key));
        }
        check_value(key, value).map_err(|why| refused(key, why))?;
    }
    Ok(())
}

fn new_value<'a>(changes: &'a Changes, key: &str) -> Option<&'a str> {
    changes
        .0
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn rewrite_line(text: &str, changes: &Changes) -> Option<String> {
    let old = parse_line(text)?;
    // A line has one of each, and nowhere to say the rest.
    let fits = changes.0.iter().all(|(key, value)| {
        let one = ["Types", "URIs", "Suites"].contains(&key.as_str());
        (one && value.split_whitespace().count() == 1) || key == "Components" || key == "Enabled"
    });
    if !fits {
        return None;
    }
    let off = match new_value(changes, "Enabled") {
        Some("yes") => false,
        Some("no") => true,
        _ => old.off,
    };
    let components = old.components.join(" ");
    let parts = [
        if off { "#" } else { "" },
        new_value(changes, "Types").unwrap_or(old.kind),
        old.options,
        new_value(changes, "URIs").unwrap_or(old.uri),
        new_value(changes, "Suites").unwrap_or(old.suite),
        new_value(changes, "Components").unwrap_or(&components),
    ];
    let said: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    let ending = &text[text.trim_end_matches(['\n', '\r']).len()..];
    Some(format!("{}{}{ending}", said.join(" "), old.comment))
}

/// Only the fields that change are written again; an emptied one is commented out.
fn rewrite_stanza(text: &str, changes: &Changes) -> Option<String> {
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::new();
    let mut found: Vec<&str> = vec![];
    // What the continuation lines of the last field become: dropped or commented out.
    let mut after: Option<bool> = None;
    for line in text.split_inclusive('\n') {
        if continues(line)
            && let Some(comment) = after
        {
            if comment {
                out.push('#');
                out.push_str(line);
            }
            continue;
        }
        after = None;
        let change = field(line).and_then(|(key, _)| Some((key, new_value(changes, key)?)));
        match change {
            Some((key, "")) => {
                out.push('#');
                out.push_str(line);
                found.push(key);
                after = Some(true);
            }
            Some((key, value)) => {
                out.push_str(&format!("{key}: {value}{ending}"));
                found.push(key);
                after = Some(false);
            }
            None => out.push_str(line),
        }
    }
    for (key, value) in &changes.0 {
        if !found.iter().any(|k| k.eq_ignore_ascii_case(key)) && !value.is_empty() {
            if !ADDABLE.contains(&key.as_str()) {
                return None;
            }
            if !out.ends_with('\n') {
                out.push_str(ending);
            }
            out.push_str(&format!("{key}: {value}{ending}"));
        }
    }
    Some(out)
}

/// A suite ending in '/' is a flat repository, which has no components; any other needs them.
fn consistent(section: &Section) -> bool {
    let suites = value(section, "Suites").unwrap_or_default();
    let none = value(section, "Components").unwrap_or_default().is_empty();
    !suites.is_empty() && suites.split_whitespace().all(|s| s.ends_with('/') == none)
}

/// The entry `was` with the changes made, or why they cannot be.
pub fn rewrite(was: &str, deb822: bool, changes: &Changes) -> Result<String, Refused> {
    check_changes(changes)?;
    let refused = |why| Refused {
        key: changes
            .0
            .first()
            .map(|(k, _)| k.clone())
            .unwrap_or_default(),
        why,
    };
    let new = if deb822 {
        rewrite_stanza(was, changes)
    } else {
        rewrite_line(was, changes)
    }
    .ok_or_else(|| refused(Refusal::Key))?;
    match blocks(&new, deb822).as_slice() {
        [block] if consistent(&block.section) => Ok(new),
        _ => Err(Refused {
            key: "Components".to_owned(),
            why: Refusal::Components,
        }),
    }
}

#[cfg(test)]
mod tests;
