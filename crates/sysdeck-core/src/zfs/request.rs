//! What can be asked, and how it is written on the wire. A request only exists if everything in
//! it passed the checks of `names`, `prop` and `secret`.

use super::{kind::Kind, prop::Property, secret::Passphrase};

mod parse;
mod run;

pub use run::{Command, Program};

/// The part of a request that is not one of the allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    List,
    Scrub {
        pool: String,
        guid: String,
        stop: bool,
    },
    CreatePool {
        name: String,
        kind: Kind,
        devices: Vec<String>,
    },
    Export {
        pool: String,
        guid: String,
    },
    CreateDataset {
        name: String,
    },
    /// A dataset encrypted with a passphrase, which is asked again each time it is loaded.
    CreateEncrypted {
        name: String,
        passphrase: Passphrase,
    },
    SetProperty {
        dataset: String,
        guid: String,
        property: Property,
        value: String,
    },
    CreateSnapshot {
        dataset: String,
        guid: String,
        label: String,
    },
    LoadKey {
        name: String,
        guid: String,
        passphrase: Passphrase,
    },
    UnloadKey {
        name: String,
        guid: String,
    },
    DestroyDataset {
        name: String,
        guid: String,
    },
    DestroySnapshot {
        name: String,
        guid: String,
    },
}

/// What stands where a passphrase would be, in what is written for people.
const HIDDEN: &str = "<hidden>";

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

impl Request {
    /// What it is, for the journal: never with a passphrase in it.
    pub fn describe(&self) -> String {
        format!("zfs {}", self.written(false).join(" "))
    }

    /// The words it is written with; the first says what it is.
    pub fn fields(&self) -> Vec<String> {
        self.written(true)
    }

    fn written(&self, secrets: bool) -> Vec<String> {
        let secret = |p: &Passphrase| {
            if secrets {
                p.expose().to_owned()
            } else {
                HIDDEN.to_owned()
            }
        };
        match self {
            Self::List => words(&["list"]),
            Self::Scrub { pool, guid, stop } => {
                words(&[if *stop { "scrub-stop" } else { "scrub" }, pool, guid])
            }
            Self::CreatePool {
                name,
                kind,
                devices,
            } => {
                let mut fields = words(&["create-pool", name, kind.word()]);
                fields.extend(devices.iter().cloned());
                fields
            }
            Self::Export { pool, guid } => words(&["export", pool, guid]),
            Self::CreateDataset { name } => words(&["create-dataset", name]),
            Self::CreateEncrypted { name, passphrase } => {
                words(&["create-encrypted", name, &secret(passphrase)])
            }
            Self::SetProperty {
                dataset,
                guid,
                property,
                value,
            } => words(&["set", dataset, guid, property.word(), value]),
            Self::CreateSnapshot {
                dataset,
                guid,
                label,
            } => words(&["snapshot", dataset, guid, label]),
            Self::LoadKey {
                name,
                guid,
                passphrase,
            } => words(&["load-key", name, guid, &secret(passphrase)]),
            Self::UnloadKey { name, guid } => words(&["unload-key", name, guid]),
            Self::DestroyDataset { name, guid } => words(&["destroy-dataset", name, guid]),
            Self::DestroySnapshot { name, guid } => words(&["destroy-snapshot", name, guid]),
        }
    }
}

#[cfg(test)]
mod tests;
