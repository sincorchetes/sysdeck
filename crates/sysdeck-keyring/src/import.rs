//! What the import of the panel does with a file: reads it, says what is in it and what the
//! keyring has already, and plans what is written. The file is the user's own and has every
//! password in plain text, so what is read from it is held in memory that is wiped and nothing
//! of it is kept anywhere (`docs/design/keyring.md`, "Importing from other managers").

use std::{fs::File, io::Read, path::PathBuf};

use sysdeck_core::keyring::batch;
use sysdeck_strength::Strength;
use zeroize::Zeroizing;

use crate::model::Item;

/// An entry of the file, and the entry of the keyring that is the same one, if there is one: the
/// same kind, name, user name and address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub item: batch::Item,
    pub existing: Option<String>,
}

/// What a file holds, counted, before anything is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub format: String,
    pub candidates: Vec<Candidate>,
    /// Entries that are one-time codes.
    pub codes: usize,
    /// Entries that are in the keyring already.
    pub present: usize,
    /// Passwords that are weak, by `sysdeck-strength`.
    pub weak: usize,
    /// Cards, identities and the other types that the keyring has no place for.
    pub other_types: usize,
    /// Entries that do not fit the limits of the keyring.
    pub unusable: usize,
}

/// What is done with an entry that is there already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Policy {
    /// Leave the one that is there.
    #[default]
    Skip,
    /// Put the one of the file in its place.
    Replace,
    /// Keep both.
    KeepBoth,
}

impl Policy {
    /// The policies in the order the box offers them.
    pub const ALL: [Self; 3] = [Self::Skip, Self::Replace, Self::KeepBoth];
}

/// The path that is typed, with `~/` as the home of the user.
fn path_of(typed: &str) -> Result<PathBuf, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("no file was named".into());
    }
    match (typed.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Ok(PathBuf::from(home).join(rest)),
        _ => Ok(PathBuf::from(typed)),
    }
}

/// The file, if it is a file and not more than the importer reads; in memory that is wiped.
fn read_file(typed: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let file = File::open(path_of(typed)?).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a file".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(sysdeck_import::MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn same(item: &batch::Item, held: &Item) -> bool {
    let attribute = |name: &str| item.attributes.get(name).map_or("", String::as_str);
    held.kind == item.kind
        && held.name == item.name
        && held.attribute("user") == attribute("user")
        && held.attribute("url") == attribute("url")
}

fn is_weak(item: &batch::Item) -> bool {
    let user = item.attributes.get("user").map_or("", String::as_str);
    item.kind == "password"
        && sysdeck_strength::rate(&item.secret, &[&item.name, user]).strength == Strength::Weak
}

/// Reads the file at `typed` and says what is in it. `held` is what the keyring has now.
pub fn prepare(typed: &str, held: &[Item]) -> Result<Preview, String> {
    let bytes = read_file(typed)?;
    let imported = sysdeck_import::read(&bytes, None).map_err(|e| e.to_string())?;
    drop(bytes);
    let mut preview = Preview {
        format: imported.format.name().to_owned(),
        candidates: Vec::new(),
        codes: 0,
        present: 0,
        weak: 0,
        other_types: imported.left_out.other_types,
        unusable: imported.left_out.unusable,
    };
    for entry in imported.entries {
        let item = batch::Item {
            kind: entry.kind.name().to_owned(),
            name: entry.name.clone(),
            attributes: entry.attributes.clone(),
            secret: entry.secret.clone(),
            notes: entry.notes.clone(),
            replaces: None,
        };
        let existing = held.iter().find(|h| same(&item, h)).map(|h| h.id.clone());
        preview.codes += usize::from(item.kind == "totp");
        preview.present += usize::from(existing.is_some());
        preview.weak += usize::from(is_weak(&item));
        preview.candidates.push(Candidate { item, existing });
    }
    Ok(preview)
}

impl Preview {
    /// What is written under `policy`: the new ones, and what is there already as the policy says.
    pub fn plan(&self, policy: Policy) -> Vec<batch::Item> {
        self.candidates
            .iter()
            .filter_map(|candidate| {
                let mut item = candidate.item.clone();
                match (&candidate.existing, policy) {
                    (None, _) | (Some(_), Policy::KeepBoth) => {}
                    (Some(_), Policy::Skip) => return None,
                    (Some(id), Policy::Replace) => item.replaces = Some(id.clone()),
                }
                Some(item)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
