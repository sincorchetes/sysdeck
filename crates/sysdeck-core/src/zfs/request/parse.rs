//! Reading the words of a request: each part is checked, and a request that is not one of the
//! allowed is refused with the name of the part that is wrong.

use super::{Invalid, Request};
use crate::zfs::{
    MAX_DEVICES,
    kind::Kind,
    names::{is_child_dataset, is_dataset, is_device, is_guid, is_label, is_pool, is_snapshot},
    prop::Property,
    secret::Passphrase,
};

fn check(ok: bool, part: &'static str) -> Result<(), Invalid> {
    ok.then_some(()).ok_or(Invalid(part))
}

fn pinned(name_ok: bool, guid: &str, part: &'static str) -> Result<(), Invalid> {
    check(name_ok, part)?;
    check(is_guid(guid), "guid")
}

fn passphrase(text: &str) -> Result<Passphrase, Invalid> {
    Passphrase::new(text).ok_or(Invalid("passphrase"))
}

impl Request {
    /// The request those words make, if they make an allowed one.
    pub fn from_fields<S: AsRef<str>>(fields: &[S]) -> Result<Self, Invalid> {
        check(fields.len() <= MAX_DEVICES + 3, "request")?;
        let words: Vec<&str> = fields.iter().map(AsRef::as_ref).collect();
        let own = |text: &str| text.to_owned();
        match words.as_slice() {
            ["list"] => Ok(Self::List),
            [verb @ ("scrub" | "scrub-stop"), pool, guid] => {
                pinned(is_pool(pool), guid, "pool")?;
                Ok(Self::Scrub {
                    pool: own(pool),
                    guid: own(guid),
                    stop: *verb == "scrub-stop",
                })
            }
            ["create-pool", name, kind, devices @ ..] => Self::new_pool(name, kind, devices),
            ["export", pool, guid] => {
                pinned(is_pool(pool), guid, "pool")?;
                Ok(Self::Export {
                    pool: own(pool),
                    guid: own(guid),
                })
            }
            ["create-dataset", name] => {
                check(is_child_dataset(name), "dataset")?;
                Ok(Self::CreateDataset { name: own(name) })
            }
            ["create-encrypted", name, secret] => {
                check(is_child_dataset(name), "dataset")?;
                Ok(Self::CreateEncrypted {
                    name: own(name),
                    passphrase: passphrase(secret)?,
                })
            }
            ["set", dataset, guid, property, value] => {
                pinned(is_dataset(dataset), guid, "dataset")?;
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
                pinned(is_dataset(dataset), guid, "dataset")?;
                check(is_label(label), "label")?;
                Ok(Self::CreateSnapshot {
                    dataset: own(dataset),
                    guid: own(guid),
                    label: own(label),
                })
            }
            ["load-key", name, guid, secret] => {
                pinned(is_child_dataset(name), guid, "dataset")?;
                Ok(Self::LoadKey {
                    name: own(name),
                    guid: own(guid),
                    passphrase: passphrase(secret)?,
                })
            }
            ["unload-key", name, guid] => {
                pinned(is_child_dataset(name), guid, "dataset")?;
                Ok(Self::UnloadKey {
                    name: own(name),
                    guid: own(guid),
                })
            }
            ["destroy-dataset", name, guid] => {
                pinned(is_child_dataset(name), guid, "dataset")?;
                Ok(Self::DestroyDataset {
                    name: own(name),
                    guid: own(guid),
                })
            }
            ["destroy-snapshot", name, guid] => {
                pinned(is_snapshot(name), guid, "snapshot")?;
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
}
