//! `.1pux`, the export of 1Password: a zip whose member `export.data` is a JSON of accounts,
//! vaults and items. Only that member is read, in memory: nothing is extracted, and no other member
//! is opened.

mod cell;
mod member;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_zip;

use serde::Deserialize;
use sysdeck_vault::Entry;
use zeroize::Zeroizing;

use self::cell::Cell;
use crate::{
    Error, LeftOut,
    build::{Item, entries},
};

pub(crate) use self::member::looks_like;

#[derive(Deserialize)]
struct Export {
    #[serde(default)]
    accounts: Vec<Account>,
}

#[derive(Deserialize)]
struct Account {
    #[serde(default)]
    vaults: Vec<Vault>,
}

#[derive(Deserialize)]
struct Vault {
    #[serde(default)]
    attrs: VaultAttrs,
    #[serde(default)]
    items: Vec<Source>,
}

#[derive(Deserialize, Default)]
struct VaultAttrs {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct Source {
    /// `001` a login, `003` a secure note; the cards, identities and the rest have no place.
    #[serde(default, rename = "categoryUuid")]
    category: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    trashed: bool,
    #[serde(default)]
    overview: Overview,
    #[serde(default)]
    details: Details,
}

#[derive(Deserialize, Default)]
struct Overview {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    urls: Vec<Address>,
}

#[derive(Deserialize)]
struct Address {
    #[serde(default)]
    url: String,
}

#[derive(Deserialize, Default)]
struct Details {
    #[serde(default, rename = "loginFields")]
    login_fields: Vec<LoginField>,
    #[serde(default, rename = "notesPlain")]
    notes: Option<Zeroizing<String>>,
    #[serde(default)]
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct LoginField {
    #[serde(default)]
    designation: String,
    #[serde(default)]
    value: Option<Cell>,
}

#[derive(Deserialize)]
struct Section {
    #[serde(default)]
    fields: Vec<SectionField>,
}

#[derive(Deserialize)]
struct SectionField {
    #[serde(default)]
    value: Option<Cell>,
}

impl Source {
    /// Whether the item was thrown away or put aside: it is not what the user has today.
    fn is_gone(&self) -> bool {
        self.trashed || matches!(self.state.as_str(), "archived" | "trashed")
    }

    fn login_field(&self, designation: &str) -> Option<&Cell> {
        self.details
            .login_fields
            .iter()
            .filter(|field| field.designation == designation)
            .filter_map(|field| field.value.as_ref())
            .find(|cell| cell.text.as_ref().is_some_and(|text| !text.is_empty()))
    }

    fn address(&self) -> &str {
        let from_list = self.overview.urls.iter().map(|a| a.url.as_str());
        std::iter::once(self.overview.url.as_str())
            .chain(from_list)
            .find(|url| !url.is_empty())
            .unwrap_or_default()
    }

    /// The first one-time code of the item, in whichever section it is kept.
    fn totp(&self) -> Zeroizing<String> {
        self.details
            .sections
            .iter()
            .flat_map(|section| &section.fields)
            .filter_map(|field| field.value.as_ref()?.totp.as_ref())
            .find(|code| !code.trim().is_empty())
            .cloned()
            .unwrap_or_default()
    }

    fn into_item(self, folder: &str) -> Item {
        let text_of = |designation| {
            self.login_field(designation)
                .and_then(|cell| cell.text.clone())
                .unwrap_or_default()
        };
        Item {
            name: self.overview.title.clone(),
            username: text_of("username").to_string(),
            url: self.address().to_owned(),
            folder: folder.to_owned(),
            password: text_of("password"),
            notes: self.details.notes.clone().unwrap_or_default(),
            totp: self.totp(),
            is_note: self.category == "003",
        }
    }
}

pub(crate) fn read(bytes: &[u8]) -> Result<(Vec<Entry>, LeftOut), Error> {
    let json = member::export_data(bytes)?;
    let export: Export = serde_json::from_slice(&json)
        .map_err(|e| Error::Malformed(format!("line {}, column {}", e.line(), e.column())))?;
    let (mut out, mut left_out) = (Vec::new(), LeftOut::default());
    let sources = export
        .accounts
        .into_iter()
        .flat_map(|account| account.vaults)
        .flat_map(|vault| {
            let name = vault.attrs.name;
            vault
                .items
                .into_iter()
                .map(move |item| (name.clone(), item))
        });
    for (folder, source) in sources {
        if source.is_gone() || !matches!(source.category.as_str(), "001" | "003") {
            left_out.other_types += 1;
            continue;
        }
        entries(&source.into_item(&folder), &mut out, &mut left_out);
    }
    Ok((out, left_out))
}
