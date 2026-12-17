use sysdeck_overlay::{Content, Key};
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::{
    entry::Entry,
    search::{Event, Search},
};

fn entry(name: &str, user: &str, one_time: bool) -> Entry {
    Entry {
        id: name.into(),
        name: name.into(),
        user: user.into(),
        url: String::new(),
        one_time,
    }
}

fn search(entries: Vec<Entry>) -> Search {
    let (acts, _) = unbounded_channel();
    let mut search = Search::new(acts);
    search.event(Event::Entries(entries));
    search
}

fn texts(search: &Search) -> Vec<String> {
    words(search).into_iter().map(|(text, _)| text).collect()
}

#[test]
fn the_box_has_a_title_the_typed_words_the_entries_and_the_keys() {
    rust_i18n::set_locale("en-US");
    let mut search = search(vec![entry("Bank", "ana", false), entry("Mail", "", true)]);
    search.key(Key::Char('a'));
    let lines = texts(&search);
    assert_eq!(lines[0], "Keyring");
    assert_eq!(lines[1], "Search: a▏");
    assert_eq!(lines[3], "> Bank  ·  ana");
    assert_eq!(lines[4], "  Mail  ·  code");
    assert!(
        lines
            .last()
            .unwrap()
            .starts_with("Enter copies the password")
    );
    let roles: Vec<Role> = words(&search).into_iter().map(|(_, role)| role).collect();
    assert_eq!(roles[3], Role::What);
    assert_eq!(roles[4], Role::Quiet);
}

#[test]
fn nothing_found_says_so() {
    rust_i18n::set_locale("en-US");
    let mut search = search(vec![entry("Bank", "", false)]);
    search.key(Key::Char('z'));
    assert!(texts(&search).contains(&"Nothing found".to_owned()));
}

#[test]
fn only_some_rows_are_drawn_and_the_list_follows_the_choice() {
    rust_i18n::set_locale("en-US");
    let many = (0..20)
        .map(|n| entry(&format!("e{n:02}"), "", false))
        .collect();
    let mut search = search(many);
    let shown = |search: &Search| -> Vec<String> {
        texts(search)
            .into_iter()
            .filter(|line| line.contains(" e"))
            .collect()
    };
    assert_eq!(shown(&search).len(), ROWS);
    assert_eq!(shown(&search)[0], "> e00");
    for _ in 0..12 {
        search.key(Key::Down);
    }
    let rows = shown(&search);
    assert_eq!(rows.len(), ROWS);
    assert_eq!(rows[ROWS - 1], "> e12");
    assert_eq!(rows[0], "  e05");
}

#[test]
fn a_failure_says_why_and_how_to_close() {
    rust_i18n::set_locale("en-US");
    for (fail, said) in [
        (Fail::NoVault, "There is no keyring yet."),
        (Fail::Locked, "The keyring was not opened."),
        (Fail::Bus, "The keyring could not be reached."),
    ] {
        let (acts, _) = unbounded_channel();
        let mut search = Search::new(acts);
        search.event(Event::Failed(fail));
        let lines = words(&search);
        assert_eq!(lines[1], (said.to_owned(), Role::Wrong));
        assert_eq!(lines.last().unwrap().0, "Esc closes");
    }
}

#[test]
fn a_choice_past_the_end_marks_the_last_entry_and_never_panics() {
    rust_i18n::set_locale("en-US");
    let mut search = search(vec![entry("a", "", false), entry("b", "", false)]);
    search.selected = 99;
    let rows: Vec<String> = texts(&search)
        .into_iter()
        .filter(|line| line.ends_with('a') || line.ends_with('b'))
        .collect();
    assert_eq!(rows, ["  a", "> b"]);
}
