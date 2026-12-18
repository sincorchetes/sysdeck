use sysdeck_overlay::{Content, Key};
use tokio::sync::mpsc::unbounded_channel;

use super::*;
use crate::{
    entry::Entry,
    search::{Event, Search},
};

fn search(labels: &[&str]) -> Search {
    let (acts, _) = unbounded_channel();
    let mut search = Search::new(acts);
    let entries = labels
        .iter()
        .enumerate()
        .map(|(id, label)| Entry {
            id: id as u64,
            label: (*label).into(),
        })
        .collect();
    search.event(Event::Entries(entries));
    search
}

fn texts(search: &Search) -> Vec<String> {
    words(search).into_iter().map(|(text, _)| text).collect()
}

#[test]
fn the_box_has_a_title_the_typed_words_the_entries_and_the_keys() {
    rust_i18n::set_locale("en-US");
    let mut search = search(&["Hello", "IMAGE 10×10"]);
    search.key(Key::Char('i'));
    let lines = texts(&search);
    assert_eq!(lines[0], "Clipboard");
    assert_eq!(lines[1], "Search: i▏");
    assert_eq!(lines[3], "> IMAGE 10×10");
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[5], "Enter puts it back on the clipboard · Esc closes");
    let roles: Vec<Role> = words(&search).into_iter().map(|(_, role)| role).collect();
    assert_eq!(roles[0], Role::Title);
    assert_eq!(roles[1], Role::Typed);
    assert_eq!(roles[3], Role::What);
}

#[test]
fn the_chosen_entry_is_marked_and_the_others_are_quiet() {
    rust_i18n::set_locale("en-US");
    let mut search = search(&["one", "two"]);
    search.key(Key::Down);
    let lines = words(&search);
    assert_eq!(lines[3], ("  one".to_owned(), Role::Quiet));
    assert_eq!(lines[4], ("> two".to_owned(), Role::What));
}

#[test]
fn nothing_found_says_so() {
    rust_i18n::set_locale("en-US");
    let mut search = search(&["one"]);
    search.key(Key::Char('z'));
    assert_eq!(texts(&search)[3], "Nothing found");
}

#[test]
fn the_list_moves_with_the_chosen_entry() {
    rust_i18n::set_locale("en-US");
    let labels: Vec<String> = (0..20).map(|n| format!("entry {n}")).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let mut search = search(&refs);
    assert_eq!(texts(&search)[3], "> entry 0");
    assert_eq!(texts(&search).len(), 3 + ROWS + 2);
    for _ in 0..10 {
        search.key(Key::Down);
    }
    let lines = texts(&search);
    assert_eq!(lines[3 + ROWS - 1], "> entry 10");
    assert_eq!(lines[3], "  entry 3");
}

#[test]
fn a_failure_says_that_the_history_is_not_running_and_that_escape_closes() {
    rust_i18n::set_locale("en-US");
    let (acts, _) = unbounded_channel();
    let mut search = Search::new(acts);
    search.event(Event::Failed);
    let lines = words(&search);
    assert_eq!(
        lines[1],
        ("The clipboard history is not running.".into(), Role::Wrong)
    );
    assert_eq!(lines[3].0, "Esc closes");
    assert_eq!(lines.len(), 4);
}
