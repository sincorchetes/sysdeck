use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    model::Private,
    panel::tests::{key, press, snapshot, with},
};

fn screen(panel: &mut SshKeysPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    let mut panel = SshKeysPanel::new();
    assert!(screen(&mut panel, 60, 4).contains("Looking for keys"));
    panel.status = Load::Loading;
    assert!(screen(&mut panel, 60, 4).contains("Looking for keys"));
}

#[test]
fn a_failure_and_an_empty_folder_are_said() {
    let mut panel = SshKeysPanel::new();
    panel.status = Load::Failed("no home".into());
    assert!(screen(&mut panel, 60, 4).contains("could not be read: no home"));
    panel.status = Load::Ready(snapshot(vec![], None));
    let text = screen(&mut panel, 60, 4);
    assert!(text.contains("No keys in ~/.ssh") && text.contains("Press g"));
}

#[test]
fn each_key_shows_its_type_its_private_half_and_whether_the_agent_holds_it() {
    let mut panel = with(vec![
        key("one", Private::Open),
        key("two", Private::Locked),
        key("pub", Private::Missing),
    ]);
    panel.status = Load::Ready(snapshot(
        vec![
            key("one", Private::Open),
            key("two", Private::Locked),
            key("pub", Private::Missing),
        ],
        Some(vec!["SHA256:two".into()]),
    ));
    let text = screen(&mut panel, 90, 8);
    for wanted in [
        "Key",
        "Type",
        "Private key",
        "Agent",
        "Comment",
        "one",
        "ed25519",
        "no passphrase",
        "passphrase",
        "not here",
        "loaded",
        "two@host",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    let one = text.lines().find(|l| l.contains("one@host")).unwrap();
    assert!(one.contains("no") && !one.contains("loaded"));
    let two = text.lines().find(|l| l.contains("two@host")).unwrap();
    assert!(two.contains("loaded"));
}

#[test]
fn without_an_agent_the_column_has_a_dash() {
    let mut panel = with(vec![key("one", Private::Open)]);
    let text = screen(&mut panel, 90, 5);
    let row = text.lines().find(|l| l.contains("one@host")).unwrap();
    assert!(row.contains(" - "), "{row}");
}

#[test]
fn the_line_below_has_the_fingerprint_of_the_key_under_the_cursor() {
    let mut panel = with(vec![key("one", Private::Open), key("two", Private::Open)]);
    assert!(screen(&mut panel, 90, 6).contains("SHA256:one"));
    press(&mut panel, KeyCode::Char('j'));
    assert!(screen(&mut panel, 90, 6).contains("SHA256:two"));
}

#[test]
fn a_question_a_failure_and_news_take_the_line_in_that_order() {
    let mut panel = with(vec![key("one", Private::Open)]);
    panel.info = Some("Made one.".into());
    assert!(screen(&mut panel, 90, 5).contains("Made one."));
    panel.notice = Some("It failed.".into());
    let text = screen(&mut panel, 90, 5);
    assert!(text.contains("It failed.") && !text.contains("Made one."));
    press(&mut panel, KeyCode::Char('x'));
    let text = screen(&mut panel, 90, 5);
    assert!(text.contains("Delete one") && !text.contains("It failed."));
}

#[test]
fn work_in_progress_is_said_when_nothing_else_is() {
    let mut panel = with(vec![key("one", Private::Open)]);
    panel.pending = 1;
    assert!(screen(&mut panel, 90, 5).contains("Working..."));
}

#[test]
fn a_long_name_is_cut_with_a_mark_and_the_rest_keeps_its_columns() {
    let long = "k".repeat(60);
    let mut long_key = key(&long, Private::Open);
    long_key.comment = "short".into();
    long_key.fingerprint = "SHA256:x".into();
    long_key.public_line = "ssh-ed25519 AAAA".into();
    let mut panel = with(vec![long_key]);
    let text = screen(&mut panel, 100, 5);
    assert!(text.contains('\u{2026}'));
    assert!(!text.contains(&long));
    assert_eq!(fit("ab", 4), "ab  ");
    assert_eq!(fit("abcdef", 4), "ab\u{2026} ");
}

#[test]
fn many_keys_scroll_to_keep_the_cursor_in_view() {
    let keys: Vec<_> = (0..30)
        .map(|n| key(&format!("k{n:02}"), Private::Open))
        .collect();
    let mut panel = with(keys);
    for _ in 0..25 {
        press(&mut panel, KeyCode::Char('j'));
    }
    let text = screen(&mut panel, 90, 8);
    assert!(text.contains("k25") && !text.contains("k00"));
}

#[test]
fn a_name_that_fills_its_column_exactly_is_cut_as_well() {
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
    assert_eq!(fit("abc", 4), "abc ");
}

#[test]
fn only_the_row_under_the_cursor_has_the_mark() {
    let mut panel = with(vec![key("one", Private::Open), key("two", Private::Open)]);
    press(&mut panel, KeyCode::Char('j'));
    let text = screen(&mut panel, 90, 6);
    let marked: Vec<_> = text.lines().filter(|l| l.contains('\u{25b8}')).collect();
    assert_eq!(marked.len(), 1);
    assert!(marked[0].contains("two@host"));
}

fn of_kind(name: &str, kind: &str) -> Key {
    Key {
        kind: kind.into(),
        ..key(name, Private::Locked)
    }
}

#[test]
fn each_key_says_how_strong_it_is_and_the_weak_ones_are_marked_as_such() {
    let mut panel = with(vec![]);
    panel.status = Load::Ready(snapshot(
        vec![
            of_kind("new", "ed25519"),
            of_kind("mid", "rsa-2048"),
            of_kind("old", "ssh-dss"),
            of_kind("odd", "mystery"),
        ],
        None,
    ));
    let text = screen(&mut panel, 110, 10);
    let line = |name: &str| text.lines().find(|l| l.contains(name)).unwrap().to_owned();
    assert!(text.contains("Strength"));
    assert!(line("new").contains("strong"));
    assert!(line("mid").contains("moderate"));
    assert!(line("old").contains("weak"));
    assert!(line("odd").contains("unknown"));
}

fn with_kex(kex: Kex) -> String {
    let mut panel = with(vec![]);
    let mut shown = snapshot(vec![key("one", Private::Locked)], None);
    shown.kex = kex;
    panel.status = Load::Ready(shown);
    screen(&mut panel, 120, 6)
}

#[test]
fn the_panel_says_what_the_openssh_of_the_machine_does_about_a_quantum_computer() {
    let on = with_kex(Kex::On(vec!["mlkem768x25519-sha256".into()]));
    assert!(on.contains("post-quantum (mlkem768x25519-sha256)"), "{on}");
    assert!(with_kex(Kex::Missing).contains("no post-quantum algorithm: update it"));
    assert!(with_kex(Kex::Off).contains("leaves no post-quantum algorithm"));
    assert!(with_kex(Kex::Unknown).contains("OpenSSH was not found"));
}

#[test]
fn the_line_of_the_key_exchange_is_the_first_one() {
    let text = with_kex(Kex::Missing);
    let first = text.lines().next().unwrap();
    assert!(first.contains("Key exchange"), "{text}");
}
