use std::collections::HashMap;

use super::*;

fn entry(name: &str, user: &str, url: &str) -> Entry {
    Entry {
        id: name.into(),
        name: name.into(),
        user: user.into(),
        url: url.into(),
        one_time: false,
    }
}

fn names(entries: &[Entry], found: &[usize]) -> Vec<String> {
    found.iter().map(|&at| entries[at].name.clone()).collect()
}

#[test]
fn the_limits_are_what_the_box_documents() {
    assert_eq!(MOST_TYPED, 64);
    assert_eq!(MOST_ENTRIES, 20_000);
}

#[test]
fn a_row_becomes_an_entry_with_its_user_and_address_and_kind() {
    let attributes = HashMap::from([
        ("user".to_owned(), "ana".to_owned()),
        ("url".to_owned(), "https://x.test".to_owned()),
    ]);
    let row = (
        "1".to_owned(),
        "totp".to_owned(),
        "Bank".to_owned(),
        attributes,
    );
    let entry = Entry::of(row).unwrap();
    assert_eq!(
        (entry.id.as_str(), entry.name.as_str(), entry.user.as_str()),
        ("1", "Bank", "ana")
    );
    assert_eq!(entry.url, "https://x.test");
    assert!(entry.one_time);
    let plain = Entry::of(("2".into(), "password".into(), "n".into(), HashMap::new())).unwrap();
    assert!(!plain.one_time);
    assert_eq!((plain.user.as_str(), plain.url.as_str()), ("", ""));
}

#[test]
fn the_passwords_of_networks_are_not_for_looking_up() {
    let row = (
        "1".to_owned(),
        "network".to_owned(),
        "wifi".to_owned(),
        HashMap::new(),
    );
    assert!(Entry::of(row).is_none());
}

#[test]
fn nothing_typed_finds_everything_by_name() {
    let all = [entry("b", "", ""), entry("A", "", ""), entry("c", "", "")];
    assert_eq!(names(&all, &find(&all, "")), ["A", "b", "c"]);
    assert_eq!(names(&all, &find(&all, "   ")), ["A", "b", "c"]);
}

#[test]
fn every_word_must_be_found_in_the_name_the_user_or_the_address_whatever_the_case() {
    let all = [
        entry("Mail", "ana", "https://imap.example.org"),
        entry("Bank", "bob", ""),
        entry("Work mail", "ANA", ""),
    ];
    assert_eq!(names(&all, &find(&all, "MAIL")), ["Mail", "Work mail"]);
    assert_eq!(names(&all, &find(&all, "mail ana")), ["Mail", "Work mail"]);
    assert_eq!(names(&all, &find(&all, "imap")), ["Mail"]);
    assert_eq!(names(&all, &find(&all, "bob")), ["Bank"]);
    assert!(find(&all, "mail bob").is_empty());
    assert!(find(&all, "zzz").is_empty());
}

#[test]
fn those_that_begin_with_the_first_word_come_first() {
    let all = [
        entry("A mail", "", ""),
        entry("Zed", "", "mail.test"),
        entry("Mail", "", ""),
    ];
    assert_eq!(names(&all, &find(&all, "mail")), ["Mail", "A mail", "Zed"]);
}
