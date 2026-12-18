//! What the import of the panel does with a file: reads it, says what is in it and what the
//! keyring has already, and plans what is written. The file is the user's own and has every
//! password in plain text, so what is read from it is held in memory that is wiped and nothing
//! of it is kept anywhere (`docs/design/keyring.md`, "Importing from other managers").

use std::{fs::File, io::Read, path::PathBuf};

use sysdeck_core::keyring::batch;
use sysdeck_import::Credentials;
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
pub(crate) fn path_of(typed: &str) -> Result<PathBuf, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err("no file was named".into());
    }
    match (typed.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Ok(PathBuf::from(home).join(rest)),
        _ => Ok(PathBuf::from(typed)),
    }
}

/// Why a file was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// It is protected and no password or key file was given.
    NeedsPassword,
    /// What was given does not open it.
    WrongPassword,
    /// A KDBX 3 has no MAC: a wrong password and a damaged file cannot be told apart.
    WrongOrDamaged,
    /// The file asks more of the machine than the usual profile of the vault, and the user was
    /// not asked yet.
    Heavy { memory_mib: u64, lanes: u64 },
    /// Anything else, in words.
    Other(String),
}

/// What was tried of a protected file when the box that asks for what opens it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tried {
    /// Nothing yet.
    Nothing,
    /// What was given does not open it.
    Wrong,
    /// What was given does not open it, or the file is damaged (KDBX 3).
    WrongOrDamaged,
}

impl From<String> for Refused {
    fn from(reason: String) -> Self {
        Self::Other(reason)
    }
}

/// The file, if it is a file and not more than `most`; in memory that is wiped.
fn read_file(typed: &str, most: usize) -> Result<Zeroizing<Vec<u8>>, String> {
    let file = File::open(path_of(typed)?).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a file".into());
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(most as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// What opens the file: the password typed, and the key file named, which is read as the file is.
fn credentials(password: Option<&str>, key_file: &str) -> Result<Credentials, String> {
    let key = key_file.trim();
    let key_file = if key.is_empty() {
        None
    } else {
        let bytes = read_file(key, sysdeck_import::MAX_KEY_FILE)?;
        if bytes.len() > sysdeck_import::MAX_KEY_FILE {
            return Err("the key file is too big".into());
        }
        Some(bytes)
    };
    Ok(Credentials {
        password: password
            .filter(|p| !p.is_empty())
            .map(|p| Zeroizing::new(p.to_owned())),
        key_file,
    })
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

/// A file whose derivation asks for more than the usual profile, if the user has not said to go
/// on: the header is read with no password, before anything is derived.
fn heavy(bytes: &[u8], confirmed: bool) -> Result<(), Refused> {
    match sysdeck_import::kdbx_derivation(bytes) {
        Ok(derivation) if !confirmed && derivation.is_heavy() => Err(Refused::Heavy {
            memory_mib: derivation.memory_kib / 1024,
            lanes: derivation.lanes,
        }),
        _ => Ok(()),
    }
}

/// Reads the file at `typed` and says what is in it. `held` is what the keyring has now;
/// `password` and `key_file` (a path, or empty) open a protected file; `confirmed` is the yes
/// of the user to a file that asks more than the usual profile.
pub fn prepare(
    typed: &str,
    held: &[Item],
    password: Option<&str>,
    key_file: &str,
    confirmed: bool,
) -> Result<Preview, Refused> {
    let bytes = read_file(typed, sysdeck_import::MAX_FILE)?;
    heavy(&bytes, confirmed)?;
    let credentials = credentials(password, key_file)?;
    let imported = sysdeck_import::read_with(&bytes, None, &credentials).map_err(|e| match e {
        sysdeck_import::Error::NeedsPassword => Refused::NeedsPassword,
        sysdeck_import::Error::WrongPassword => Refused::WrongPassword,
        sysdeck_import::Error::DecryptOrPaddingFailure => Refused::WrongOrDamaged,
        other => Refused::Other(other.to_string()),
    })?;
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
mod heavy_tests;
#[cfg(test)]
mod tests;
