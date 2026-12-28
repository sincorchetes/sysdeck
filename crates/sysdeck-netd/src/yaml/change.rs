//! Each change sysdeck offers, made on the parsed files.

use serde_json::{Value, json};
use sysdeck_core::netplan::{Change, Section};

use super::{OWN_FILE, Parsed, Refusal, declarations, over, section};
use crate::ip::{self, Node};

/// The file at a place that `place` or `own` gave. It is always there; one that were not is
/// answered as what is not declared, and nothing is written.
fn file_at(files: &mut [Parsed], at: usize) -> Result<&mut Parsed, Refusal> {
    files.get_mut(at).ok_or(Refusal::Missing)
}

/// The mapping under `network.<section>`, made if it is not there.
fn entry(file: &mut Parsed, kind: Section) -> Result<&mut Node, Refusal> {
    let unreadable = Refusal::Unreadable(file.name.clone());
    let root = file.root.as_object_mut().ok_or(unreadable.clone())?;
    let network = root
        .entry("network")
        .or_insert_with(|| json!({"version": 2}))
        .as_object_mut()
        .ok_or(unreadable.clone())?;
    let section = network.entry(kind.key()).or_insert_with(|| json!({}));
    if section.is_null() {
        *section = json!({});
    }
    section.as_object_mut().ok_or(unreadable)
}

/// The one interface node a change edits.
fn node<'a>(file: &'a mut Parsed, kind: Section, name: &str) -> Result<&'a mut Node, Refusal> {
    let value = entry(file, kind)?.entry(name).or_insert_with(|| json!({}));
    if value.is_null() {
        *value = json!({});
    }
    value.as_object_mut().ok_or(Refusal::Missing)
}

/// Where an interface is declared, if in one place.
fn place(files: &[Parsed], name: &str) -> Result<Option<(usize, Section)>, Refusal> {
    match declarations(files, name).as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        _ => Err(Refusal::Several),
    }
}

fn own(files: &mut Vec<Parsed>) -> usize {
    match files.iter().position(|f| f.name == OWN_FILE) {
        Some(at) => at,
        None => {
            files.push(Parsed {
                name: OWN_FILE.to_owned(),
                root: json!({"network": {"version": 2}}),
            });
            files.len().saturating_sub(1)
        }
    }
}

/// Whether something is built on the interface.
fn used(files: &[Parsed], name: &str) -> bool {
    files.iter().any(|file| {
        Section::ALL.into_iter().any(|kind| {
            section(file, kind)
                .into_iter()
                .flatten()
                .filter_map(|(_, node)| node.as_object())
                .any(|node| over(node).iter().any(|n| n == name))
        })
    })
}

/// Declares a new virtual interface in sysdeck's file.
fn add(files: &mut Vec<Parsed>, name: &str, kind: Section, value: Value) -> Result<usize, Refusal> {
    if !declarations(files, name).is_empty() {
        return Err(Refusal::Exists);
    }
    let at = own(files);
    entry(file_at(files, at)?, kind)?.insert(name.to_owned(), value);
    Ok(at)
}

/// A member of a bridge or bond: it must be free and without addresses of its own, and
/// netplan wants it declared.
fn enlist(files: &mut Vec<Parsed>, name: &str) -> Result<(), Refusal> {
    if used(files, name) {
        return Err(Refusal::InUse);
    }
    match place(files, name)? {
        Some((at, kind)) => {
            let node = node(file_at(files, at)?, kind, name)?;
            let addressed =
                node.contains_key("addresses") || ip::truth(node.get("dhcp4")) == Some(true);
            if addressed {
                Err(Refusal::InUse)
            } else {
                Ok(())
            }
        }
        None => {
            let at = own(files);
            entry(file_at(files, at)?, Section::Ethernet)?.insert(name.to_owned(), json!({}));
            Ok(())
        }
    }
}

/// Makes the change and returns the index of the files it touched.
pub(super) fn change(files: &mut Vec<Parsed>, change: &Change) -> Result<Vec<usize>, Refusal> {
    match change {
        Change::SetIp(name, config) => {
            let (at, kind) = place(files, name)?.ok_or(Refusal::Missing)?;
            let node = node(file_at(files, at)?, kind, name)?;
            if !ip::writable(node) {
                return Err(Refusal::Complex);
            }
            ip::write(node, config);
            Ok(vec![at])
        }
        Change::SetEnabled(name, on) => {
            let (at, kind) = place(files, name)?.ok_or(Refusal::Missing)?;
            let node = node(file_at(files, at)?, kind, name)?;
            if *on {
                node.remove("activation-mode");
            } else {
                node.insert("activation-mode".into(), json!("off"));
            }
            Ok(vec![at])
        }
        Change::AddVlan { name, link, id } => {
            if declarations(files, link).is_empty() {
                return Err(Refusal::Missing);
            }
            let at = add(files, name, Section::Vlan, json!({"id": id, "link": link}))?;
            Ok(vec![at])
        }
        Change::AddBridge { name, members } => {
            for member in members {
                enlist(files, member)?;
            }
            let value = json!({"interfaces": members});
            let at = add(files, name, Section::Bridge, value)?;
            Ok(vec![at])
        }
        Change::AddBond {
            name,
            mode,
            members,
        } => {
            for member in members {
                enlist(files, member)?;
            }
            let value = json!({"interfaces": members, "parameters": {"mode": mode}});
            let at = add(files, name, Section::Bond, value)?;
            Ok(vec![at])
        }
        Change::Delete(name) => {
            let (at, kind) = place(files, name)?.ok_or(Refusal::Missing)?;
            if !kind.is_virtual() {
                return Err(Refusal::NotVirtual);
            }
            if used(files, name) {
                return Err(Refusal::InUse);
            }
            entry(file_at(files, at)?, kind)?.remove(name);
            Ok(vec![at])
        }
    }
}
