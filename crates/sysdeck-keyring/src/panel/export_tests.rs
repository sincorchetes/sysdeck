//! The keys of an export: where to write it, and the password, twice.

use super::{
    tests::{open_with_two, press, sent, type_in},
    *,
};
use crate::{
    job::{Done, Failure},
    secret::Secret,
};

fn shown(panel: &mut KeyringPanel) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn typed(panel: &mut KeyringPanel, path: &str, password: &str, again: &str) {
    press(panel, KeyCode::Char('E'));
    type_in(panel, path);
    press(panel, KeyCode::Tab);
    type_in(panel, password);
    press(panel, KeyCode::Tab);
    type_in(panel, again);
    press(panel, KeyCode::Enter);
}

#[test]
fn e_asks_for_the_file_and_the_password_twice_and_sends_the_export() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('E'));
    assert!(panel.captures_text());
    assert!(shown(&mut panel).contains("Export as a KDBX file"));
    press(&mut panel, KeyCode::Esc);
    typed(&mut panel, " ~/out.kdbx ", "correct horse", "correct horse");
    assert_eq!(
        sent(&mut panel),
        [Command::Export {
            path: "~/out.kdbx".into(),
            password: Secret::new("correct horse"),
        }]
    );
    assert!(!panel.captures_text());
}

#[test]
fn nothing_is_sent_without_a_file_a_password_or_the_same_twice() {
    for (path, password, again) in [
        ("", "pw", "pw"),
        ("/x/out.kdbx", "", ""),
        ("/x/out.kdbx", "pw", "pW"),
        ("/x/out.kdbx", "pw", ""),
    ] {
        let mut panel = open_with_two();
        typed(&mut panel, path, password, again);
        assert!(
            sent(&mut panel).is_empty(),
            "{path:?} {password:?} {again:?}"
        );
        assert!(panel.captures_text(), "the box stays");
    }
}

#[test]
fn the_box_says_how_strong_the_password_is_and_what_was_written_is_said() {
    let mut panel = open_with_two();
    press(&mut panel, KeyCode::Char('E'));
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "abc");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    assert!(shown(&mut panel).to_lowercase().contains("weak"));
    panel.pending = 2;
    panel.arrived(Message::Done(Ok(Done::Exported { count: 7 })));
    assert!(
        panel
            .info
            .as_deref()
            .unwrap()
            .starts_with("7 entries are written")
    );
    panel.arrived(Message::Done(Err(Failure::Export(
        "there is a file there already".into(),
    ))));
    assert_eq!(
        panel.notice.as_deref(),
        Some("The file could not be written: there is a file there already")
    );
}
