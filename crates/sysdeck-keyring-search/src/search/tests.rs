use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::*;

fn entry(id: &str, name: &str, user: &str, one_time: bool) -> Entry {
    Entry {
        id: id.into(),
        name: name.into(),
        user: user.into(),
        url: String::new(),
        one_time,
    }
}

fn open() -> (Search, UnboundedReceiver<Act>) {
    let (acts, received) = unbounded_channel();
    let mut search = Search::new(acts);
    assert!(search.event(Event::Entries(vec![
        entry("1", "Bank", "ana", false),
        entry("2", "Mail", "", false),
        entry("3", "Mail code", "bob", true),
    ])));
    (search, received)
}

fn type_in(search: &mut Search, text: &str) {
    for c in text.chars() {
        assert!(search.key(Key::Char(c)));
    }
}

#[test]
fn nothing_is_shown_until_the_keyring_is_open_and_listed() {
    let (acts, _) = unbounded_channel();
    let mut search = Search::new(acts);
    assert!(search.lines().is_none());
    assert!(!search.key(Key::Enter));
    assert!(!search.key(Key::Char('a')));
    search.event(Event::Entries(vec![]));
    assert!(search.lines().is_some());
}

#[test]
fn typing_narrows_the_list_and_backspace_widens_it_and_the_first_is_chosen() {
    let (mut search, _) = open();
    assert_eq!(search.found().len(), 3);
    type_in(&mut search, "mail");
    assert_eq!(search.found().len(), 2);
    assert_eq!(search.selected, 0);
    assert!(search.key(Key::Backspace));
    assert_eq!(search.typed, "mai");
    for _ in 0..3 {
        search.key(Key::Backspace);
    }
    assert_eq!(search.found().len(), 3);
}

#[test]
fn the_arrows_move_the_choice_and_stop_at_both_ends() {
    let (mut search, _) = open();
    search.key(Key::Up);
    assert_eq!(search.selected, 0);
    search.key(Key::Down);
    search.key(Key::Down);
    assert_eq!(search.selected, 2);
    search.key(Key::Down);
    assert_eq!(search.selected, 2);
    search.key(Key::Up);
    assert_eq!(search.selected, 1);
    type_in(&mut search, "b");
    assert_eq!(search.selected, 0);
}

#[test]
fn enter_asks_for_the_secret_of_the_chosen_entry_and_the_box_goes() {
    let (mut search, mut received) = open();
    search.key(Key::Down);
    assert!(search.key(Key::Enter));
    assert_eq!(
        received.try_recv().unwrap(),
        Act::Secret {
            id: "2".into(),
            one_time: false
        }
    );
    assert!(search.lines().is_none());
    assert!(search.entries.is_empty() && search.typed.is_empty());
    assert!(!search.key(Key::Enter));
    assert!(received.try_recv().is_err());
}

#[test]
fn a_one_time_entry_is_asked_for_by_its_code() {
    let (mut search, mut received) = open();
    type_in(&mut search, "code");
    search.key(Key::Enter);
    assert_eq!(
        received.try_recv().unwrap(),
        Act::Secret {
            id: "3".into(),
            one_time: true
        }
    );
}

#[test]
fn tab_copies_the_user_and_does_nothing_for_an_entry_without_one() {
    let (mut search, mut received) = open();
    assert!(search.key(Key::Tab));
    assert_eq!(received.try_recv().unwrap(), Act::Text("ana".into()));
    let (mut search, mut received) = open();
    search.key(Key::Down);
    assert!(!search.key(Key::Tab));
    assert!(received.try_recv().is_err());
    assert!(search.lines().is_some());
}

#[test]
fn enter_with_nothing_found_does_nothing() {
    let (mut search, mut received) = open();
    type_in(&mut search, "zzz");
    assert!(!search.key(Key::Enter));
    assert!(received.try_recv().is_err());
}

#[test]
fn escape_goes_without_choosing() {
    let (mut search, mut received) = open();
    assert!(search.key(Key::Escape));
    assert_eq!(received.try_recv().unwrap(), Act::Quit);
    assert!(search.lines().is_none());
}

#[test]
fn a_failure_is_shown_and_only_escape_answers_it() {
    let (acts, mut received) = unbounded_channel();
    let mut search = Search::new(acts);
    search.event(Event::Failed(Fail::Locked));
    assert!(search.lines().is_some());
    assert!(!search.key(Key::Char('a')));
    assert!(!search.key(Key::Enter));
    assert!(received.try_recv().is_err());
    assert!(search.key(Key::Escape));
    assert_eq!(received.try_recv().unwrap(), Act::Quit);
}

#[test]
fn what_is_typed_and_what_is_kept_have_limits() {
    let (mut search, _) = open();
    for _ in 0..MOST_TYPED {
        assert!(search.key(Key::Char('x')));
    }
    assert!(!search.key(Key::Char('x')));
    assert_eq!(search.typed.chars().count(), MOST_TYPED);
    let (acts, _) = unbounded_channel();
    let mut search = Search::new(acts);
    let many = (0..MOST_ENTRIES + 5)
        .map(|n| entry(&n.to_string(), "e", "", false))
        .collect();
    search.event(Event::Entries(many));
    assert_eq!(search.entries.len(), MOST_ENTRIES);
}
