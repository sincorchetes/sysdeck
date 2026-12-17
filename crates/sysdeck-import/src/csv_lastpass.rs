//! The CSV that LastPass exports: `url,username,password,totp,extra,name,grouping,fav` (the
//! `totp` column is not in the older ones). A secure note has the address `http://sn`, and its
//! text is in `extra`.

use sysdeck_vault::Entry;
use zeroize::Zeroizing;

use crate::{
    Error, LeftOut,
    build::{Item, entries},
    csv::{columns, field, rows},
};

const NOTE_URL: &str = "http://sn";

pub(crate) fn read(text: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    let rows = rows(text)?;
    let header = rows.first().ok_or(Error::NotRecognised)?;
    let [url, user, password, totp, extra, name, group] = columns(
        header,
        [
            "url", "username", "password", "totp", "extra", "name", "grouping",
        ],
    );
    if url.is_none() || name.is_none() {
        return Err(Error::Malformed("the header has no url and name".into()));
    }
    let (mut out, mut left_out) = (Vec::new(), LeftOut::default());
    for row in &rows[1..] {
        let is_note = field(row, url) == NOTE_URL;
        let item = Item {
            name: field(row, name).to_owned(),
            url: if is_note {
                String::new()
            } else {
                field(row, url).to_owned()
            },
            username: field(row, user).to_owned(),
            folder: field(row, group).to_owned(),
            password: Zeroizing::new(field(row, password).to_owned()),
            notes: Zeroizing::new(field(row, extra).to_owned()),
            totp: Zeroizing::new(field(row, totp).to_owned()),
            is_note,
        };
        entries(&item, &mut out, &mut left_out);
    }
    Ok((out, left_out))
}
