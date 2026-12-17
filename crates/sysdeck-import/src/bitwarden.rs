//! The JSON that Bitwarden exports without encryption.

use std::collections::HashMap;

use serde::Deserialize;
use sysdeck_vault::Entry;
use zeroize::Zeroizing;

use crate::{
    Error, LeftOut,
    build::{Item, entries},
};

#[derive(Deserialize)]
struct Export {
    #[serde(default)]
    encrypted: bool,
    #[serde(default)]
    folders: Vec<Folder>,
    items: Vec<Source>,
}

#[derive(Deserialize)]
struct Folder {
    id: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct Source {
    /// 1 login, 2 secure note, 3 card, 4 identity.
    #[serde(rename = "type")]
    kind: u8,
    #[serde(default)]
    name: String,
    #[serde(default)]
    notes: Option<Zeroizing<String>>,
    #[serde(default, rename = "folderId")]
    folder: Option<String>,
    #[serde(default)]
    fields: Vec<Field>,
    #[serde(default)]
    login: Option<Login>,
}

#[derive(Deserialize)]
struct Field {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    value: Option<Zeroizing<String>>,
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<Zeroizing<String>>,
    #[serde(default)]
    totp: Option<Zeroizing<String>>,
    #[serde(default)]
    uris: Vec<Uri>,
}

#[derive(Deserialize)]
struct Uri {
    #[serde(default)]
    uri: Option<String>,
}

/// The notes of an item, with its extra fields after them (the vault has no place for fields).
fn notes_of(source: &Source) -> Zeroizing<String> {
    let mut notes = Zeroizing::new(source.notes.as_deref().cloned().unwrap_or_default());
    for field in &source.fields {
        let (Some(name), Some(value)) = (&field.name, &field.value) else {
            continue;
        };
        if !notes.is_empty() {
            notes.push('\n');
        }
        notes.push_str(&format!("{name}: {}", value.as_str()));
    }
    notes
}

pub(crate) fn read(text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    let export: Export = serde_json::from_str(text)
        .map_err(|e| Error::Malformed(format!("line {}, column {}", e.line(), e.column())))?;
    if export.encrypted {
        return Err(Error::Encrypted);
    }
    if export.items.len() > sysdeck_vault::limits::MAX_ENTRIES {
        return Err(Error::TooMany(export.items.len()));
    }
    let folders: HashMap<&str, &str> = export
        .folders
        .iter()
        .map(|f| (f.id.as_str(), f.name.as_str()))
        .collect();
    let (mut out, mut left_out) = (Vec::new(), LeftOut::default());
    for source in &export.items {
        if !matches!(source.kind, 1 | 2) {
            left_out.other_types += 1;
            continue;
        }
        let login = source.login.as_ref();
        let item = Item {
            name: source.name.clone(),
            username: login.and_then(|l| l.username.clone()).unwrap_or_default(),
            url: login
                .and_then(|l| l.uris.first())
                .and_then(|u| u.uri.clone())
                .unwrap_or_default(),
            folder: source
                .folder
                .as_deref()
                .and_then(|id| folders.get(id))
                .map(|name| (*name).to_owned())
                .unwrap_or_default(),
            password: login.and_then(|l| l.password.clone()).unwrap_or_default(),
            notes: notes_of(source),
            totp: login.and_then(|l| l.totp.clone()).unwrap_or_default(),
            is_note: source.kind == 2,
        };
        entries(&item, &mut out, &mut left_out);
    }
    Ok((out, left_out))
}
