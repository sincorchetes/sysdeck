//! The CSV that KeePass 2 and KeePassXC export: `"Group","Title","Username","Password","URL",
//! "Notes"`, and KeePassXC adds `"TOTP"` and more (`docs/design/keyring.md`, "As built in 8,
//! KeePass"). KeePassXC writes the name of the root group first in `Group` (`Passwords/Email`),
//! which is the name of the file and not a folder, so it is dropped; the file of KeePassXC is the
//! one that has a `TOTP` column.

use sysdeck_vault::Entry;

use crate::{
    Error, LeftOut,
    build::entries,
    csv::{columns, field, rows},
    keepass_kdbx::item::item,
};

const REQUIRED: [&str; 4] = ["group", "title", "username", "password"];

/// Whether the first line (in lower case) is the header of this format.
pub(crate) fn looks_like(header: &str) -> bool {
    let names: Vec<&str> = header
        .split(',')
        .map(|name| name.trim().trim_matches('"').trim())
        .collect();
    REQUIRED.iter().all(|required| names.contains(required))
}

pub(crate) fn read(text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    let rows = rows(text)?;
    let header = rows.first().ok_or(Error::NotRecognised)?;
    let [group, title, user, password, url, notes, totp] = columns(
        header,
        [
            "group", "title", "username", "password", "url", "notes", "totp",
        ],
    );
    if title.is_none() || password.is_none() {
        return Err(Error::Malformed(
            "the header has no title and password".into(),
        ));
    }
    let (mut out, mut left_out) = (Vec::new(), LeftOut::default());
    for row in &rows[1..] {
        let folder = folder_of(field(row, group), totp.is_some());
        let name_of = |name: &str| {
            [
                ("Title", title),
                ("UserName", user),
                ("Password", password),
                ("URL", url),
                ("Notes", notes),
                ("otp", totp),
            ]
            .into_iter()
            .find(|(key, _)| *key == name)
            .map(|(_, at)| field(row, at))
        };
        entries(&item(folder, name_of), &mut out, &mut left_out);
    }
    Ok((out, left_out))
}

/// The folder of a row: its group, without the root group that KeePassXC puts first.
fn folder_of(group: &str, root_first: bool) -> String {
    if root_first {
        group
            .split_once('/')
            .map_or("", |(_, rest)| rest)
            .to_owned()
    } else {
        group.to_owned()
    }
}

#[cfg(test)]
mod tests;
