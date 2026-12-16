//! What each request needs to be done: the polkit action that allows it, the sub-service that
//! runs it, what it must still be when it is run, and the command line it becomes.

use super::Request;
use crate::{
    wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_KEY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ},
    zfs::{class::Class, kind::Kind, secret::Passphrase},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Zpool,
    Zfs,
}

/// A program and its arguments, one by one: no shell reads them. A passphrase is not an
/// argument: it is given on the standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: Program,
    pub args: Vec<String>,
    pub stdin: Option<Passphrase>,
}

fn command(program: Program, args: &[&str]) -> Command {
    Command {
        program,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        stdin: None,
    }
}

impl Request {
    /// The action of polkit that must allow it.
    pub fn action(&self) -> &'static str {
        match self.class() {
            Class::Read => ACTION_ZFS_READ,
            Class::Destroy => ACTION_ZFS_DESTROY,
            Class::Key => ACTION_ZFS_KEY,
            Class::Dataset | Class::Pool | Class::Create => ACTION_ZFS_MANAGE,
        }
    }

    /// The sub-service that runs it, and the only one that will.
    pub fn class(&self) -> Class {
        match self {
            Self::List => Class::Read,
            Self::CreateDataset { .. } | Self::SetProperty { .. } | Self::CreateSnapshot { .. } => {
                Class::Dataset
            }
            Self::Scrub { .. } | Self::Export { .. } => Class::Pool,
            Self::CreatePool { .. } => Class::Create,
            Self::DestroyDataset { .. } | Self::DestroySnapshot { .. } => Class::Destroy,
            Self::CreateEncrypted { .. } | Self::LoadKey { .. } | Self::UnloadKey { .. } => {
                Class::Key
            }
        }
    }

    /// What it changes, as the name and guid it must still have: `(is a pool, name, guid)`.
    pub fn pinned(&self) -> Option<(bool, &str, &str)> {
        match self {
            Self::Scrub { pool, guid, .. } | Self::Export { pool, guid } => {
                Some((true, pool, guid))
            }
            Self::SetProperty { dataset, guid, .. }
            | Self::CreateSnapshot { dataset, guid, .. } => Some((false, dataset, guid)),
            Self::LoadKey { name, guid, .. }
            | Self::UnloadKey { name, guid }
            | Self::DestroyDataset { name, guid }
            | Self::DestroySnapshot { name, guid } => Some((false, name, guid)),
            Self::List
            | Self::CreatePool { .. }
            | Self::CreateDataset { .. }
            | Self::CreateEncrypted { .. } => None,
        }
    }

    /// The command that does it; `None` for what only reads.
    pub fn command(&self) -> Option<Command> {
        Some(match self {
            Self::List => return None,
            Self::Scrub {
                pool, stop: false, ..
            } => command(Program::Zpool, &["scrub", pool]),
            Self::Scrub {
                pool, stop: true, ..
            } => command(Program::Zpool, &["scrub", "-s", pool]),
            Self::CreatePool {
                name,
                kind,
                devices,
            } => new_pool(name, *kind, devices),
            Self::Export { pool, .. } => command(Program::Zpool, &["export", pool]),
            Self::CreateDataset { name } => command(Program::Zfs, &["create", "-u", name]),
            Self::CreateEncrypted { name, passphrase } => {
                let options = [
                    "encryption=aes-256-gcm",
                    "keyformat=passphrase",
                    "keylocation=prompt",
                ];
                let mut args = vec!["create".to_owned(), "-u".to_owned()];
                options
                    .iter()
                    .for_each(|o| args.extend(["-o".to_owned(), (*o).to_owned()]));
                args.push(name.clone());
                Command {
                    program: Program::Zfs,
                    args,
                    stdin: Some(passphrase.clone()),
                }
            }
            Self::SetProperty {
                dataset,
                property,
                value,
                ..
            } => command(
                Program::Zfs,
                &["set", &format!("{}={value}", property.word()), dataset],
            ),
            Self::CreateSnapshot { dataset, label, .. } => {
                command(Program::Zfs, &["snapshot", &format!("{dataset}@{label}")])
            }
            Self::LoadKey {
                name, passphrase, ..
            } => Command {
                stdin: Some(passphrase.clone()),
                ..command(Program::Zfs, &["load-key", name])
            },
            Self::UnloadKey { name, .. } => command(Program::Zfs, &["unload-key", name]),
            Self::DestroyDataset { name, .. } | Self::DestroySnapshot { name, .. } => {
                command(Program::Zfs, &["destroy", name])
            }
        })
    }
}

fn new_pool(name: &str, kind: Kind, devices: &[String]) -> Command {
    // Not mounted, and not in the cache file, which this sandbox does not write.
    let mut args = ["create", "-m", "none", "-o", "cachefile=none", name]
        .map(str::to_owned)
        .to_vec();
    if kind != Kind::Stripe {
        args.push(kind.word().to_owned());
    }
    args.extend(devices.iter().cloned());
    Command {
        program: Program::Zpool,
        args,
        stdin: None,
    }
}
