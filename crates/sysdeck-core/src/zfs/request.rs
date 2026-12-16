//! What can be asked, how it is written on the wire, and the command line each ask becomes.
//! A request only exists if everything in it passed the checks of `names` and `prop`.

use super::{
    MAX_DEVICES,
    kind::Kind,
    names::{is_child_dataset, is_dataset, is_device, is_guid, is_label, is_pool, is_snapshot},
    prop::Property,
};
use crate::wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ};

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
    DestroyDataset {
        name: String,
        guid: String,
    },
    DestroySnapshot {
        name: String,
        guid: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Zpool,
    Zfs,
}

/// A program and its arguments, one by one: no shell reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: Program,
    pub args: Vec<String>,
}

fn command(program: Program, args: &[&str]) -> Command {
    Command {
        program,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
    }
}

fn check(ok: bool, part: &'static str) -> Result<(), Invalid> {
    ok.then_some(()).ok_or(Invalid(part))
}

impl Request {
    /// The action of polkit that must allow it.
    pub fn action(&self) -> &'static str {
        match self {
            Self::List => ACTION_ZFS_READ,
            Self::DestroyDataset { .. } | Self::DestroySnapshot { .. } => ACTION_ZFS_DESTROY,
            _ => ACTION_ZFS_MANAGE,
        }
    }

    /// What it is, for the journal.
    pub fn describe(&self) -> String {
        let fields = self.fields();
        format!("zfs {}", fields.join(" "))
    }

    /// The words it is written with; the first says what it is.
    pub fn fields(&self) -> Vec<String> {
        let own = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        match self {
            Self::List => own(&["list"]),
            Self::Scrub { pool, guid, stop } => {
                own(&[if *stop { "scrub-stop" } else { "scrub" }, pool, guid])
            }
            Self::CreatePool {
                name,
                kind,
                devices,
            } => {
                let mut fields = own(&["create-pool", name, kind.word()]);
                fields.extend(devices.iter().cloned());
                fields
            }
            Self::Export { pool, guid } => own(&["export", pool, guid]),
            Self::CreateDataset { name } => own(&["create-dataset", name]),
            Self::SetProperty {
                dataset,
                guid,
                property,
                value,
            } => own(&["set", dataset, guid, property.word(), value]),
            Self::CreateSnapshot {
                dataset,
                guid,
                label,
            } => own(&["snapshot", dataset, guid, label]),
            Self::DestroyDataset { name, guid } => own(&["destroy-dataset", name, guid]),
            Self::DestroySnapshot { name, guid } => own(&["destroy-snapshot", name, guid]),
        }
    }

    /// The request those words make, if they make an allowed one.
    pub fn from_fields<S: AsRef<str>>(fields: &[S]) -> Result<Self, Invalid> {
        check(fields.len() <= MAX_DEVICES + 3, "request")?;
        let words: Vec<&str> = fields.iter().map(AsRef::as_ref).collect();
        let own = |text: &str| text.to_owned();
        match words.as_slice() {
            ["list"] => Ok(Self::List),
            [verb @ ("scrub" | "scrub-stop"), pool, guid] => {
                check(is_pool(pool), "pool")?;
                check(is_guid(guid), "guid")?;
                Ok(Self::Scrub {
                    pool: own(pool),
                    guid: own(guid),
                    stop: *verb == "scrub-stop",
                })
            }
            ["create-pool", name, kind, devices @ ..] => Self::new_pool(name, kind, devices),
            ["export", pool, guid] => {
                check(is_pool(pool), "pool")?;
                check(is_guid(guid), "guid")?;
                Ok(Self::Export {
                    pool: own(pool),
                    guid: own(guid),
                })
            }
            ["create-dataset", name] => {
                check(is_child_dataset(name), "dataset")?;
                Ok(Self::CreateDataset { name: own(name) })
            }
            ["set", dataset, guid, property, value] => {
                check(is_dataset(dataset), "dataset")?;
                check(is_guid(guid), "guid")?;
                let property = Property::parse(property).ok_or(Invalid("property"))?;
                check(property.accepts(value), "value")?;
                Ok(Self::SetProperty {
                    dataset: own(dataset),
                    guid: own(guid),
                    property,
                    value: own(value),
                })
            }
            ["snapshot", dataset, guid, label] => {
                check(is_dataset(dataset), "dataset")?;
                check(is_guid(guid), "guid")?;
                check(is_label(label), "label")?;
                Ok(Self::CreateSnapshot {
                    dataset: own(dataset),
                    guid: own(guid),
                    label: own(label),
                })
            }
            ["destroy-dataset", name, guid] => {
                check(is_child_dataset(name), "dataset")?;
                check(is_guid(guid), "guid")?;
                Ok(Self::DestroyDataset {
                    name: own(name),
                    guid: own(guid),
                })
            }
            ["destroy-snapshot", name, guid] => {
                check(is_snapshot(name), "snapshot")?;
                check(is_guid(guid), "guid")?;
                Ok(Self::DestroySnapshot {
                    name: own(name),
                    guid: own(guid),
                })
            }
            _ => Err(Invalid("request")),
        }
    }

    fn new_pool(name: &str, kind: &str, devices: &[&str]) -> Result<Self, Invalid> {
        check(is_pool(name), "pool")?;
        let kind = Kind::parse(kind).ok_or(Invalid("kind"))?;
        check(devices.len() >= kind.fewest(), "devices")?;
        check(devices.iter().all(|d| is_device(d)), "device")?;
        let mut sorted = devices.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        check(sorted.len() == devices.len(), "device")?;
        let devices = devices.iter().map(|d| (*d).to_owned()).collect();
        Ok(Self::CreatePool {
            name: name.to_owned(),
            kind,
            devices,
        })
    }

    /// What it changes, as the name and guid it must still have: `(is a pool, name, guid)`.
    pub fn pinned(&self) -> Option<(bool, &str, &str)> {
        match self {
            Self::Scrub { pool, guid, .. } | Self::Export { pool, guid } => {
                Some((true, pool, guid))
            }
            Self::SetProperty { dataset, guid, .. }
            | Self::CreateSnapshot { dataset, guid, .. } => Some((false, dataset, guid)),
            Self::DestroyDataset { name, guid } | Self::DestroySnapshot { name, guid } => {
                Some((false, name, guid))
            }
            Self::List | Self::CreatePool { .. } | Self::CreateDataset { .. } => None,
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
            } => {
                // Not mounted, and not in the cache file, which this sandbox does not write.
                let mut args = [
                    "create",
                    "-m",
                    "none",
                    "-o",
                    "cachefile=none",
                    name.as_str(),
                ]
                .map(str::to_owned)
                .to_vec();
                if *kind != Kind::Stripe {
                    args.push(kind.word().to_owned());
                }
                args.extend(devices.iter().cloned());
                Command {
                    program: Program::Zpool,
                    args,
                }
            }
            Self::Export { pool, .. } => command(Program::Zpool, &["export", pool]),
            Self::CreateDataset { name } => command(Program::Zfs, &["create", "-u", name]),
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
            Self::DestroyDataset { name, .. } | Self::DestroySnapshot { name, .. } => {
                command(Program::Zfs, &["destroy", name])
            }
        })
    }
}

#[cfg(test)]
mod tests;
