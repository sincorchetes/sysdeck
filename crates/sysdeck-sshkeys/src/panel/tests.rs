use super::*;
use crate::{
    job::{Done, Failure},
    model::Private,
    store::Error,
};

pub(crate) fn key(name: &str, private: Private) -> Key {
    Key {
        name: name.into(),
        kind: "ed25519".into(),
        fingerprint: format!("SHA256:{name}"),
        comment: format!("{name}@host"),
        private,
        public_line: format!("ssh-ed25519 AAAA{name} {name}@host"),
    }
}

pub(crate) fn snapshot(keys: Vec<Key>, agent: Option<Vec<String>>) -> Snapshot {
    Snapshot {
        keys,
        agent,
        folder: "~/.ssh".into(),
        kex: crate::kex::Kex::default(),
    }
}

/// A panel that has read these keys.
pub(crate) fn with(keys: Vec<Key>) -> SshKeysPanel {
    let mut panel = SshKeysPanel::new();
    panel.status = Load::Ready(snapshot(keys, None));
    panel
}

pub(crate) fn two() -> SshKeysPanel {
    with(vec![key("one", Private::Open), key("two", Private::Locked)])
}

pub(crate) fn press(panel: &mut SshKeysPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub(crate) fn type_in(panel: &mut SshKeysPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

/// What was queued for the job.
pub(crate) fn sent(panel: &mut SshKeysPanel) -> Vec<Command> {
    let rx = panel.waiting.as_mut().expect("the job was not started");
    let mut all = Vec::new();
    while let Ok(command) = rx.try_recv() {
        all.push(command);
    }
    all
}

#[test]
fn the_panel_is_named_and_starts_the_job_once() {
    let mut panel = SshKeysPanel::new();
    assert_eq!((panel.id(), panel.icon()), (ID, "\u{f084}"));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.status, Load::Loading);
}

#[test]
fn the_cursor_moves_and_stops_at_the_ends_and_stays_on_its_key() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.current().unwrap().name, "two");
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.current().unwrap().name, "one");
    press(&mut panel, KeyCode::Char('j'));
    panel.status = Load::Ready(snapshot(
        vec![
            key("zero", Private::Open),
            key("one", Private::Open),
            key("two", Private::Open),
        ],
        None,
    ));
    assert_eq!(panel.current().unwrap().name, "two");
    panel.status = Load::Ready(snapshot(vec![key("one", Private::Open)], None));
    assert_eq!(
        panel.current().unwrap().name,
        "one",
        "its key is gone: the first"
    );
}

#[test]
fn keys_do_nothing_without_the_focus_or_without_keys() {
    let mut panel = two();
    assert!(
        panel
            .handle_key(KeyCode::Char('x'), Focus::Sidebar)
            .is_empty()
    );
    assert!(panel.deleting.is_none());
    let mut none = with(vec![]);
    for code in "jkgcepaux".chars().map(KeyCode::Char) {
        press(&mut none, code);
    }
    assert_eq!(none.pending, 0);
    assert!(none.deleting.is_none() && none.take_clipboard().is_none());
}

#[test]
fn enter_gives_the_public_key_to_the_clipboard_once() {
    let mut panel = two();
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        panel.take_clipboard().as_deref(),
        Some("ssh-ed25519 AAAAone one@host")
    );
    assert_eq!(panel.take_clipboard(), None);
    assert!(panel.info.as_ref().unwrap().contains("one"));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.take_clipboard().unwrap().contains("AAAAtwo"));
}

#[test]
fn x_asks_and_only_a_y_deletes_the_key_that_was_shown() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.captures_text() && panel.deleting.is_some());
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.deleting.is_none() && !panel.captures_text());
    assert!(sent(&mut panel).is_empty());
    let mut yes = two();
    press(&mut yes, KeyCode::Char('x'));
    press(&mut yes, KeyCode::Char('y'));
    assert_eq!(
        sent(&mut yes),
        [Command::Delete {
            name: "one".into(),
            fingerprint: "SHA256:one".into()
        }]
    );
}

#[test]
fn r_asks_to_read_the_folder_again() {
    let mut panel = two();
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(sent(&mut panel), [Command::Refresh]);
}

#[test]
fn what_was_done_is_said_and_a_new_key_gets_the_cursor() {
    let mut panel = two();
    panel.pending = 2;
    panel.apply(Box::new(Message::Done(Ok(Done::Made("two".into())))));
    assert_eq!(panel.pending, 1);
    assert!(panel.info.as_ref().unwrap().contains("two"));
    assert_eq!(panel.current().unwrap().name, "two");
    panel.apply(Box::new(Message::Done(Err(Failure::Store(Error::Changed)))));
    assert_eq!(panel.pending, 0);
    assert!(panel.notice.as_ref().unwrap().contains("changed"));
    panel.apply(Box::new(Message::Done(Err(Failure::Store(
        Error::Passphrase,
    )))));
    assert!(panel.notice.as_ref().unwrap().contains("passphrase"));
}

#[test]
fn what_is_read_is_shown_and_what_cannot_be_is_said() {
    let mut panel = SshKeysPanel::new();
    panel.apply(Box::new(Message::State(Ok(snapshot(vec![], None)))));
    assert!(matches!(panel.status, Load::Ready(_)));
    panel.apply(Box::new(Message::State(Err("no home".into()))));
    assert_eq!(panel.status, Load::Failed("no home".into()));
    panel.apply(Box::new("something else"));
    assert_eq!(panel.status, Load::Failed("no home".into()));
}

#[test]
fn a_full_queue_says_it_is_busy() {
    let mut panel = two();
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('r'));
    }
    assert_eq!(panel.pending, QUEUED_COMMANDS);
    assert!(panel.notice.is_some());
}

#[test]
fn the_keys_are_in_the_help() {
    let groups = two().shortcuts();
    let keys: Vec<_> = groups
        .iter()
        .flat_map(|g| g.shortcuts.iter())
        .map(|s| s.keys.as_str())
        .collect();
    for wanted in ["j/k", "g", "e", "p", "a", "u", "x", "r"] {
        assert!(keys.contains(&wanted), "{wanted}");
    }
}

#[test]
fn the_title_and_the_help_are_said() {
    let panel = SshKeysPanel::new();
    assert_eq!(panel.title(), "SSH keys");
    assert!(panel.help().contains("copy public key") && panel.help().contains("g: new"));
}

#[test]
fn the_box_that_is_open_is_drawn_over_the_panel() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = two();
    press(&mut panel, KeyCode::Char('g'));
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..30)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(text.contains("New SSH key") && text.contains("File name"));
}
