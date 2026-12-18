//! The four changes a user makes, as pure functions: the `mimeapps.list` as it is in, the one
//! that results out. Nothing is written until [`save_user`](crate::save_user).

use crate::error::Error;
use crate::limits::MAX_IDS;
use crate::mimeapps::{MimeApps, Section};
use crate::names::{valid_desktop_id, valid_mime_type};

/// Makes `id` the default application of `mime`: first of the list, the others stay behind it
/// as fallbacks. It is also taken out of the removed list, or the choice would be void.
pub fn set_default(apps: &MimeApps, mime: &str, id: &str) -> Result<MimeApps, Error> {
    check(mime, Some(id))?;
    let mut list = vec![id.to_owned()];
    list.extend(without(apps.list(Section::Default, mime), id));
    list.truncate(MAX_IDS);
    let mut out = apps.clone();
    out.set_list(Section::Default, mime, &list)?;
    forget(&mut out, Section::Removed, mime, id)?;
    Ok(out)
}

/// Drops the default of `mime` (the other applications of the list too).
pub fn unset_default(apps: &MimeApps, mime: &str) -> Result<MimeApps, Error> {
    check(mime, None)?;
    let mut out = apps.clone();
    out.set_list(Section::Default, mime, &[])?;
    Ok(out)
}

/// Says that `id` opens `mime` as well: added, and taken out of the removed list.
pub fn add_association(apps: &MimeApps, mime: &str, id: &str) -> Result<MimeApps, Error> {
    check(mime, Some(id))?;
    let mut out = apps.clone();
    remember(&mut out, Section::Added, mime, id)?;
    forget(&mut out, Section::Removed, mime, id)?;
    Ok(out)
}

/// Says that `id` must not open `mime`: removed, and taken out of the added list and out of the
/// defaults.
pub fn remove_association(apps: &MimeApps, mime: &str, id: &str) -> Result<MimeApps, Error> {
    check(mime, Some(id))?;
    let mut out = apps.clone();
    forget(&mut out, Section::Added, mime, id)?;
    forget(&mut out, Section::Default, mime, id)?;
    remember(&mut out, Section::Removed, mime, id)?;
    Ok(out)
}

fn check(mime: &str, id: Option<&str>) -> Result<(), Error> {
    if !valid_mime_type(mime) {
        return Err(Error::Invalid("MIME type"));
    }
    match id {
        Some(id) if !valid_desktop_id(id) => Err(Error::Invalid("desktop file id")),
        _ => Ok(()),
    }
}

fn without(list: Vec<String>, id: &str) -> impl Iterator<Item = String> {
    list.into_iter().filter(move |other| other != id)
}

/// Puts `id` at the end of the list, if it is not in it.
fn remember(apps: &mut MimeApps, section: Section, mime: &str, id: &str) -> Result<(), Error> {
    let mut list = apps.list(section, mime);
    if list.iter().any(|other| other == id) {
        return Ok(());
    }
    list.push(id.to_owned());
    apps.set_list(section, mime, &list)
}

/// Takes `id` out of the list, if it is in it (the file is not touched otherwise).
fn forget(apps: &mut MimeApps, section: Section, mime: &str, id: &str) -> Result<(), Error> {
    let list = apps.list(section, mime);
    if !list.iter().any(|other| other == id) {
        return Ok(());
    }
    let rest: Vec<String> = without(list, id).collect();
    apps.set_list(section, mime, &rest)
}

#[cfg(test)]
mod tests;
