//! The CSV that Bitwarden exports: `folder,favorite,type,name,notes,fields,reprompt,login_uri,
//! login_username,login_password,login_totp`.

use sysdeck_vault::Entry;
use zeroize::Zeroizing;

use crate::{
    Error, LeftOut,
    build::{Item, entries},
    csv::{columns, field, rows},
};

pub(crate) fn read(text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    let rows = rows(text)?;
    let header = rows.first().ok_or(Error::NotRecognised)?;
    let [folder, kind, name, notes, fields, uri, user, password, totp] = columns(
        header,
        [
            "folder",
            "type",
            "name",
            "notes",
            "fields",
            "login_uri",
            "login_username",
            "login_password",
            "login_totp",
        ],
    );
    if kind.is_none() || name.is_none() {
        return Err(Error::Malformed("the header has no type and name".into()));
    }
    let (mut out, mut left_out) = (Vec::new(), LeftOut::default());
    for row in &rows[1..] {
        let kind = field(row, kind).trim().to_ascii_lowercase();
        if kind != "login" && kind != "note" {
            left_out.other_types += 1;
            continue;
        }
        let mut notes = Zeroizing::new(field(row, notes).to_owned());
        let extra = field(row, fields);
        if !extra.is_empty() {
            if !notes.is_empty() {
                notes.push('\n');
            }
            notes.push_str(extra);
        }
        let item = Item {
            name: field(row, name).to_owned(),
            // More than one address is written one to a line: the first is the address.
            url: field(row, uri).lines().next().unwrap_or("").to_owned(),
            username: field(row, user).to_owned(),
            folder: field(row, folder).to_owned(),
            password: Zeroizing::new(field(row, password).to_owned()),
            notes,
            totp: Zeroizing::new(field(row, totp).to_owned()),
            is_note: kind == "note",
        };
        entries(&item, &mut out, &mut left_out);
    }
    Ok((out, left_out))
}
