//! What the methods of the service share: reading a secret from its pipe, the kind of an entry,
//! the line for the journal, and the fields of an entry.

use std::collections::HashMap;

use sysdeck_vault::{Kind, SlotKind};
use zbus::{OwnedFd, message::Header};
use zeroize::Zeroizing;

use super::Failure;
use crate::{
    pipe,
    state::{Fields, Planned},
};
use sysdeck_core::keyring::batch;

pub(super) fn text(fd: OwnedFd) -> Result<Zeroizing<String>, Failure> {
    pipe::take(fd.into()).map_err(|why| Failure::Invalid(format!("not allowed: secret ({why:?})")))
}

pub(super) fn kind(word: &str) -> Result<Kind, Failure> {
    Kind::parse(word).ok_or_else(|| Failure::Invalid("not allowed: kind".into()))
}

/// A line for the journal: who, and what. Never a secret.
pub(super) fn note(header: &Header<'_>, what: &str) {
    let who = header.sender().map_or("?", |sender| sender.as_str());
    eprintln!("sysdeck-keyringd: {who} {what}");
}

pub(super) fn give(secret: &str) -> Result<OwnedFd, Failure> {
    pipe::give(secret)
        .map(Into::into)
        .map_err(|_| Failure::Failed("the secret could not be given".into()))
}

pub(super) fn fields(
    name: &str,
    attributes: HashMap<String, String>,
    secret: OwnedFd,
    notes: OwnedFd,
) -> Result<Fields, Failure> {
    Ok(Fields {
        name: name.to_owned(),
        attributes: attributes.into_iter().collect(),
        secret: text(secret)?,
        notes: text(notes)?,
    })
}

/// The kind of a slot, by its word.
pub(super) fn slot_kind(word: &str) -> Result<SlotKind, Failure> {
    match word {
        "own" => Ok(SlotKind::Own),
        "login" => Ok(SlotKind::Login),
        "recovery" => Ok(SlotKind::Recovery),
        _ => Err(Failure::Invalid("not allowed: slot".into())),
    }
}

/// The word of a kind of slot.
pub(super) fn slot_word(kind: SlotKind) -> String {
    match kind {
        SlotKind::Own => "own",
        SlotKind::Login => "login",
        SlotKind::Recovery => "recovery",
    }
    .to_owned()
}

/// What a batch says, as the vault would take it: a kind that holds a secret of the user (never a
/// network's), and the same limits as an entry that comes by `Add`.
pub(super) fn plan(fd: OwnedFd) -> Result<Vec<Planned>, Failure> {
    let bytes = pipe::take_up_to(fd.into(), batch::MAX_BATCH)
        .map_err(|why| Failure::Invalid(format!("not allowed: batch ({why:?})")))?;
    let items = batch::decode(&bytes)
        .map_err(|why| Failure::Invalid(format!("not allowed: batch ({why:?})")))?;
    items
        .into_iter()
        .map(|item| {
            let kind = kind(&item.kind).and_then(|kind| match kind {
                Kind::Network => Err(Failure::Invalid("not allowed: kind".into())),
                other => Ok(other),
            })?;
            Ok(Planned {
                replaces: item.replaces,
                kind,
                fields: Fields {
                    name: item.name,
                    attributes: item.attributes,
                    secret: item.secret,
                    notes: item.notes,
                },
            })
        })
        .collect()
}
