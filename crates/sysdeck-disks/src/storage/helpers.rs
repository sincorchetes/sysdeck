//! Helper functions for `org.freedesktop.UDisks2` D-Bus calls and error mapping.

use std::collections::HashMap;

use zbus::Variant;

use super::{
    Trouble,
    parse::{valid_block_path, valid_drive_path},
};
use crate::model::{FsKind, clean};

pub(super) type Options<'a> = HashMap<&'a str, Variant<'a>>;

pub(super) fn format_options<'a>(
    fs: FsKind,
    label: &'a str,
    passphrase: Option<&'a str>,
) -> Options<'a> {
    let mut opts = Options::new();
    if !label.is_empty() {
        opts.insert("label", Variant::from(label));
    }
    if fs.takes_ownership() {
        opts.insert("take-ownership", Variant::from(true));
    }
    if let Some(secret) = passphrase {
        opts.insert("encrypt.passphrase", Variant::from(secret));
        opts.insert("encrypt.type", Variant::from("luks2"));
    }
    opts
}

/// Whether the object has no such interface (a drive that is not ATA has no `Drive.Ata`).
pub(super) fn is_unknown_interface(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::FDO(e) => matches!(**e, zbus::fdo::Error::UnknownInterface(_)),
        zbus::Error::MethodError(name, _, _) => {
            name.as_str() == "org.freedesktop.DBus.Error.UnknownInterface"
        }
        _ => false,
    }
}

pub(super) fn require_block(path: &str) -> Result<(), Trouble> {
    valid_block_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::Other("refused unexpected UDisks2 block path".into()))
}

pub(super) fn require_drive(path: &str) -> Result<(), Trouble> {
    valid_drive_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::Other("refused unexpected UDisks2 drive path".into()))
}

pub(super) fn trouble(error: zbus::Error) -> Trouble {
    let missing = match &error {
        zbus::Error::FDO(e) => matches!(
            **e,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    };
    if missing {
        return Trouble::NoService;
    }
    match error {
        zbus::Error::MethodError(_, Some(msg), _) if !msg.is_empty() => Trouble::Other(clean(&msg)),
        other => {
            let text = other.to_string();
            let words = text.split_once(": ").map_or(text.as_str(), |(_, r)| r);
            Trouble::Other(clean(words))
        }
    }
}
