//! The key that asks for a copy now: asked about first, one call for the source the cursor is on,
//! and what came of it said.

use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::tests::{calendar, fake, key, opened, screen};
use crate::model::Failure;

fn lines() -> Vec<String> {
    vec![
        "volume vg0/data".into(),
        "volume zfs:tank/home".into(),
        calendar("vg0/data", "current", "no", "1700000000", "-", "3600"),
        calendar("zfs:tank/home", "new", "no", "-", "-", "now"),
    ]
}

fn runs(fake: &crate::fake::Fake) -> Vec<String> {
    fake.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|call| call.starts_with("run "))
        .cloned()
        .collect()
}

#[tokio::test]
async fn the_key_asks_first_and_nothing_is_started_by_asking() {
    let fake = fake(&lines());
    let mut panel = opened(&fake).await;
    assert!(!panel.captures_text());
    key(&mut panel, KeyCode::Char('b')).await;
    assert!(
        panel.captures_text(),
        "every key is the answer while it waits"
    );
    let screen = screen(&mut panel);
    assert!(screen.contains("Back up \"vg0/data\" now?"), "{screen}");
    assert!(screen.contains("y: back up"), "{screen}");
    assert!(runs(&fake).is_empty());
}

#[tokio::test]
async fn any_key_but_y_is_no_and_the_question_goes_away() {
    for no in [
        KeyCode::Char('n'),
        KeyCode::Esc,
        KeyCode::Char('q'),
        KeyCode::Enter,
        KeyCode::Char('Y'),
    ] {
        let fake = fake(&lines());
        let mut panel = opened(&fake).await;
        key(&mut panel, KeyCode::Char('b')).await;
        key(&mut panel, no).await;
        assert!(!panel.captures_text(), "{no:?}");
        assert!(runs(&fake).is_empty(), "{no:?}");
        assert!(!screen(&mut panel).contains("now?"), "{no:?}");
    }
}

#[tokio::test]
async fn yes_asks_for_the_source_under_the_cursor_a_volume_or_a_dataset() {
    let fake = fake(&lines());
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Char('b')).await;
    key(&mut panel, KeyCode::Char('y')).await;
    assert_eq!(runs(&fake), ["run vg0/data"]);
    let said = screen(&mut panel);
    assert!(
        said.contains("A copy of \"vg0/data\" was asked for and has begun"),
        "{said}"
    );
    key(&mut panel, KeyCode::Char('j')).await;
    assert!(
        !screen(&mut panel).contains("has begun"),
        "the next key clears what was said"
    );
    key(&mut panel, KeyCode::Char('b')).await;
    assert!(screen(&mut panel).contains("Back up \"zfs:tank/home\" now?"));
    key(&mut panel, KeyCode::Char('y')).await;
    assert_eq!(runs(&fake), ["run vg0/data", "run zfs:tank/home"]);
    assert!(!panel.captures_text());
}

#[tokio::test]
async fn a_copy_that_does_not_begin_says_why_in_words() {
    for failure in [Failure::Denied, Failure::Failed, Failure::Refused] {
        let fake = fake(&lines());
        *fake.ran.lock().unwrap() = Err(failure);
        let mut panel = opened(&fake).await;
        key(&mut panel, KeyCode::Char('b')).await;
        key(&mut panel, KeyCode::Char('y')).await;
        let said = screen(&mut panel);
        assert!(
            said.contains("The copy of \"vg0/data\" did not begin."),
            "{said}"
        );
        let words = crate::text::failure(failure);
        assert!(said.contains(&words), "{failure:?}: {said}");
        assert!(!said.contains("has begun"), "{said}");
    }
}

#[tokio::test]
async fn there_is_nothing_to_copy_while_nothing_is_read_or_listed() {
    let fake = fake(&[]);
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Char('b')).await;
    assert!(!panel.captures_text());
    assert!(runs(&fake).is_empty());
    let mut loading = crate::status::StatusPanel::new(fake.clone());
    let jobs = loading.handle_key(KeyCode::Char('b'), Focus::Work);
    assert!(jobs.is_empty() && !loading.captures_text());
}

#[tokio::test]
async fn the_key_is_listed_and_a_key_in_another_focus_does_nothing() {
    let fake = fake(&lines());
    let mut panel = opened(&fake).await;
    let listed: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|group| group.shortcuts.iter().map(|s| s.keys.clone()))
        .collect();
    assert!(listed.contains(&"b".to_owned()), "{listed:?}");
    let jobs = panel.handle_key(KeyCode::Char('b'), Focus::Sidebar);
    assert!(jobs.is_empty() && !panel.captures_text());
}

#[tokio::test]
async fn a_subvolume_is_asked_about_with_its_whole_name_and_asked_for_as_written() {
    let name = format!(
        "btrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/{}",
        ["a1b2c3d4e5f"; 16].join("/")
    );
    let fake = fake(&[
        format!("volume {name}"),
        calendar(&name, "new", "no", "-", "-", "now"),
    ]);
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Char('b')).await;
    // The name is longer than a line of the screen, so it wraps: it is whole when the rows are read
    // one after the other.
    let squash = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && *c != '"')
            .collect()
    };
    let asked = squash(&screen(&mut panel));
    assert!(asked.contains(&squash(&format!("Back up \"{name}\" now?"))));
    key(&mut panel, KeyCode::Char('y')).await;
    assert_eq!(runs(&fake), [format!("run {name}")]);
    let said = squash(&screen(&mut panel));
    assert!(said.contains(&squash(&format!("A copy of \"{name}\" was asked for"))));
}
