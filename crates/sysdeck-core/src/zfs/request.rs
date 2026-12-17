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

    /// The words it is written with, a passphrase included: for the socket of the program that
    /// runs ZFS, where it stays in memory that is wiped. The first says what it is.
    pub fn fields(&self) -> Vec<String> {
        self.written(true)
    }

    /// The passphrase it carries, if it carries one.
    pub fn secret(&self) -> Option<&Passphrase> {
        match self {
            Self::CreateEncrypted { passphrase, .. } | Self::LoadKey { passphrase, .. } => {
                Some(passphrase)
            }
            _ => None,
        }
    }

    /// The words that go over the bus: all but the passphrase, which goes in a pipe of its own
    /// (`Passphrase::into_pipe`) so that no message holds it.
    pub fn bus_fields(&self) -> Vec<String> {
        let mut fields = self.written(false);
        if self.secret().is_some() {
            fields.pop();
        }
        fields
    }

    /// The request that the words of the bus and the passphrase from its pipe make.
    pub fn from_bus<S: AsRef<str>>(fields: &[S], secret: &Passphrase) -> Result<Self, Invalid> {
        let mut words: Vec<&str> = fields.iter().map(AsRef::as_ref).collect();
        words.push(secret.expose());
        let request = Self::from_fields(&words)?;
        // A request that has no passphrase must not come by the way of the ones that have.
        if request.secret().is_some() {
            Ok(request)
        } else {
            Err(Invalid("request"))
        }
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
