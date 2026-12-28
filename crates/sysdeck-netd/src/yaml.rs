//! netplan's configuration as a set of files: reading the interfaces they declare, and making
//! one change. Pure: it takes texts and gives texts back, and is given no path.

use serde_json::{Value, json};
use sysdeck_core::netplan::{Change, Interface, Section, is_interface};

use crate::ip;

mod change;

/// The file sysdeck makes for what no other file declares.
pub const OWN_FILE: &str = "90-sysdeck.yaml";
const MAX_INTERFACES: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// A file is not YAML netplan would read, so none is changed.
    Unreadable(String),
    Missing,
    Exists,
    /// Declared in more than one file, where a change would be merged, not replaced.
    Several,
    /// It says something a rewrite would lose.
    Complex,
    NotVirtual,
    InUse,
}

/// A file: its name and what it holds.
pub type File = (String, String);

struct Parsed {
    name: String,
    root: Value,
}

fn parse(files: &[File]) -> Result<Vec<Parsed>, Refusal> {
    files
        .iter()
        .map(|(name, text)| {
            let root: Value = if text.trim().is_empty() {
                json!({})
            } else {
                serde_saphyr::from_str(text).map_err(|_| Refusal::Unreadable(name.clone()))?
            };
            root.is_object()
                .then(|| Parsed {
                    name: name.clone(),
                    root,
                })
                .ok_or_else(|| Refusal::Unreadable(name.clone()))
        })
        .collect()
}

fn section(file: &Parsed, section: Section) -> Option<&ip::Node> {
    file.root.get("network")?.get(section.key())?.as_object()
}

/// Every declaration of an interface: which file and which section.
fn declarations(files: &[Parsed], name: &str) -> Vec<(usize, Section)> {
    files
        .iter()
        .enumerate()
        .flat_map(|(at, file)| {
            Section::ALL
                .into_iter()
                .filter(move |s| section(file, *s).is_some_and(|m| m.contains_key(name)))
                .map(move |s| (at, s))
        })
        .collect()
}

/// The interfaces something is made on: members of bridges and bonds, links of VLANs.
fn over(node: &ip::Node) -> Vec<String> {
    let members = node.get("interfaces").and_then(Value::as_array);
    let link = node.get("link").and_then(Value::as_str);
    members
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain(link)
        .filter(|n| is_interface(n))
        .take(16)
        .map(str::to_owned)
        .collect()
}

pub fn interfaces(files: &[File]) -> Result<Vec<Interface>, Refusal> {
    let parsed = parse(files)?;
    let mut found: Vec<Interface> = Vec::new();
    for file in &parsed {
        for kind in Section::ALL {
            for (name, node) in section(file, kind).into_iter().flatten() {
                let known = found.iter().any(|i| &i.name == name);
                if known || !is_interface(name) || found.len() == MAX_INTERFACES {
                    continue;
                }
                let node = node.as_object().cloned().unwrap_or_default();
                let mode = node.get("activation-mode").and_then(Value::as_str);
                found.push(Interface {
                    name: name.clone(),
                    section: kind,
                    file: file.name.clone(),
                    enabled: mode != Some("off")
                        && ip::truth(node.get("activation-mode")) != Some(false),
                    over: over(&node),
                    ip: ip::read(&node),
                });
            }
        }
    }
    Ok(found)
}

/// netplan refuses an empty section, so those left empty go.
fn tidy(root: &mut Value) {
    if let Some(network) = root.get_mut("network").and_then(Value::as_object_mut) {
        network.retain(|_, v| v.as_object().is_none_or(|m| !m.is_empty()));
    }
}

/// The new text of each file the change touches.
pub fn apply(files: &[File], request: &Change) -> Result<Vec<File>, Refusal> {
    let mut parsed = parse(files)?;
    let mut touched = change::change(&mut parsed, request)?;
    // A new member may have been declared in sysdeck's file too.
    if let Some(at) = parsed.iter().position(|f| f.name == OWN_FILE) {
        touched.push(at);
    }
    touched.sort_unstable();
    touched.dedup();
    let mut written = Vec::new();
    for at in touched {
        // The places are the ones the change gave back, which are of this list.
        let Some(file) = parsed.get_mut(at) else {
            continue;
        };
        tidy(&mut file.root);
        let before = files.iter().find(|(name, _)| *name == file.name);
        if before.is_some_and(|(_, text)| same(text, &file.root)) {
            continue;
        }
        let text = serde_saphyr::to_string(&file.root)
            .map_err(|_| Refusal::Unreadable(file.name.clone()))?;
        written.push((file.name.clone(), text));
    }
    read_back(&written, &parsed)?;
    Ok(written)
}

/// What is written must be read back as the same document that was changed: a text that is not
/// is never put on disk.
fn read_back(written: &[File], changed: &[Parsed]) -> Result<(), Refusal> {
    for (read, (name, _)) in parse(written)?.iter().zip(written) {
        let same = changed
            .iter()
            .any(|f| f.name == *name && f.root == read.root);
        if !same {
            return Err(Refusal::Unreadable(name.clone()));
        }
    }
    Ok(())
}

/// Whether the text already says this, so the file is left with its comments.
fn same(text: &str, root: &Value) -> bool {
    serde_saphyr::from_str::<Value>(text).is_ok_and(|before| before == *root)
}

#[cfg(test)]
mod tests;
