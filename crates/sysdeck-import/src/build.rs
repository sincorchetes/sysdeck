//! Entries of the vault out of what a manager says of one login or note: the same for every format.

use sysdeck_vault::{Entry, Kind, limits::*};
use zeroize::Zeroizing;

use crate::LeftOut;

/// What a manager says of one item.
#[derive(Default)]
pub(crate) struct Item {
    pub name: String,
    pub username: String,
    pub url: String,
    pub folder: String,
    pub password: Zeroizing<String>,
    pub notes: Zeroizing<String>,
    pub totp: Zeroizing<String>,
    /// A secure note: what is in `notes` is the secret.
    pub is_note: bool,
}

/// A text for an attribute or a name: no control character, and no longer than the vault takes.
fn clean(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(most)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Line ends as the vault keeps them, and nothing else that is a control character.
fn lines(text: &str) -> Zeroizing<String> {
    Zeroizing::new(
        text.replace("\r\n", "\n")
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect(),
    )
}

/// The name of the entry: the one of the item, or what says what it is.
fn name_of(item: &Item) -> String {
    [&item.name, &item.url, &item.username]
        .into_iter()
        .map(|text| clean(text, MAX_NAME))
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| "(no name)".to_owned())
}

fn complete(mut entry: Entry, item: &Item) -> Entry {
    for (key, value) in [
        ("username", &item.username),
        ("url", &item.url),
        ("folder", &item.folder),
    ] {
        let value = clean(value, MAX_ATTRIBUTE_VALUE);
        if !value.is_empty() {
            entry.attributes.insert(key.to_owned(), value);
        }
    }
    entry
}

/// Whether the vault would take the entry, as if it had its id.
fn fits(entry: &Entry) -> bool {
    let mut probe = entry.clone();
    probe.id = "0".repeat(32);
    probe.check().is_ok()
}

/// The entries of an item (a login, and its one-time code as an entry of its own), or the count
/// of what did not fit.
pub(crate) fn entries(item: &Item, out: &mut Vec<Entry>, left_out: &mut LeftOut) {
    let name = name_of(item);
    let (kind, secret, notes) = if item.is_note {
        (Kind::Secret, lines(&item.notes), Zeroizing::default())
    } else {
        (Kind::Password, item.password.clone(), lines(&item.notes))
    };
    let mut main = complete(Entry::new(kind, &name, &secret), item);
    main.notes = notes;
    if fits(&main) {
        out.push(main);
    } else {
        left_out.unusable += 1;
        return;
    }
    if !item.totp.trim().is_empty() {
        let code_name = clean(&format!("{name} (code)"), MAX_NAME);
        let code = complete(Entry::new(Kind::Totp, &code_name, item.totp.trim()), item);
        if fits(&code) {
            out.push(code);
        } else {
            left_out.unusable += 1;
        }
    }
}
