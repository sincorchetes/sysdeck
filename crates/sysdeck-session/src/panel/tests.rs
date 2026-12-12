use ratatui::{Terminal, backend::TestBackend};
use tokio::sync::mpsc;

use super::*;
use crate::testing::Fake;

/// Runs the jobs the way the shell does, and gives what they told the panel back to it.
async fn finish(panel: &mut SessionPanel<Fake>, jobs: Vec<Job>) {
    let (tx, mut rx) = mpsc::channel(8);
    for job in jobs {
        job.into_future(tx.clone()).await;
    }
    drop(tx);
    while let Some(update) = rx.recv().await {
        panel.apply(update.message);
    }
}

async fn press(panel: &mut SessionPanel<Fake>, codes: &[KeyCode]) {
    for code in codes {
        let jobs = panel.handle_key(*code, Focus::Work);
        finish(panel, jobs).await;
    }
}

fn asked(fake: &Fake) -> Vec<Choice> {
    fake.asked.lock().unwrap().clone()
}

fn panel() -> (SessionPanel<Fake>, Fake) {
    let fake = Fake::default();
    (SessionPanel::new(fake.clone()), fake)
}

#[tokio::test]
async fn locking_and_suspending_do_not_ask() {
    let (mut panel, fake) = panel();
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('3')]).await;
    assert_eq!(asked(&fake), [Choice::Lock, Choice::Suspend]);
}

#[tokio::test]
async fn powering_off_asks_and_only_a_y_does_it() {
    let (mut panel, fake) = panel();
    press(&mut panel, &[KeyCode::Char('6')]).await;
    assert_eq!(panel.asking, Some(Choice::PowerOff));
    assert!(panel.captures_text());
    assert!(asked(&fake).is_empty());

    press(&mut panel, &[KeyCode::Char('y')]).await;
    assert_eq!(asked(&fake), [Choice::PowerOff]);
    assert_eq!(panel.asking, None);
}

#[tokio::test]
async fn any_other_key_leaves_the_question_and_does_nothing() {
    for code in [
        KeyCode::Char('n'),
        KeyCode::Esc,
        KeyCode::Enter,
        KeyCode::Char('q'),
    ] {
        let (mut panel, fake) = panel();
        press(&mut panel, &[KeyCode::Char('5'), code]).await;
        assert!(asked(&fake).is_empty(), "{code:?}");
        assert_eq!(panel.asking, None, "{code:?}");
    }
}

#[tokio::test]
async fn what_was_asked_is_what_is_done_whatever_the_cursor_does() {
    let (mut panel, fake) = panel();
    press(&mut panel, &[KeyCode::Char('5')]).await;
    panel.cursor = 5;
    press(&mut panel, &[KeyCode::Char('y')]).await;
    assert_eq!(asked(&fake), [Choice::Reboot]);
}

#[tokio::test]
async fn the_cursor_moves_within_the_list_and_enter_takes_the_one_under_it() {
    let (mut panel, fake) = panel();
    press(
        &mut panel,
        &[
            KeyCode::Up,
            KeyCode::Char('j'),
            KeyCode::Down,
            KeyCode::Char('k'),
        ],
    )
    .await;
    assert_eq!(panel.cursor, 1);
    for _ in 0..9 {
        press(&mut panel, &[KeyCode::Down]).await;
    }
    assert_eq!(panel.cursor, 5);
    press(
        &mut panel,
        &[KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Enter],
    )
    .await;
    assert_eq!(asked(&fake), [Choice::Suspend]);
}

#[tokio::test]
async fn what_the_machine_cannot_do_is_not_offered_or_chosen_by_number() {
    let fake = Fake {
        cannot: vec![Choice::Hibernate],
        ..Fake::default()
    };
    let mut panel = SessionPanel::new(fake.clone());
    let jobs = panel.on_open();
    finish(&mut panel, jobs).await;
    assert!(!panel.choices.contains(&Choice::Hibernate));
    press(&mut panel, &[KeyCode::Char('4')]).await;
    assert!(asked(&fake).is_empty());
}

#[tokio::test]
async fn a_key_outside_the_menu_numbers_does_nothing() {
    let (mut panel, fake) = panel();
    press(
        &mut panel,
        &[KeyCode::Char('0'), KeyCode::Char('7'), KeyCode::Char('x')],
    )
    .await;
    assert!(asked(&fake).is_empty());
}

#[tokio::test]
async fn keys_with_the_focus_elsewhere_do_nothing() {
    let (mut panel, fake) = panel();
    let jobs = panel.handle_key(KeyCode::Enter, Focus::Sidebar);
    finish(&mut panel, jobs).await;
    assert!(asked(&fake).is_empty());
}

#[tokio::test]
async fn doing_it_closes_a_launcher_and_failing_does_not() {
    let (mut panel, _) = panel();
    press(&mut panel, &[KeyCode::Enter]).await;
    assert!(panel.take_launched());
    assert!(!panel.take_launched());

    let fake = Fake {
        fails: true,
        ..Fake::default()
    };
    let mut panel = SessionPanel::new(fake);
    press(&mut panel, &[KeyCode::Enter]).await;
    assert!(!panel.take_launched());
    assert!(
        panel
            .note
            .as_deref()
            .is_some_and(|note| note.contains("denied"))
    );
}

#[test]
fn it_says_what_it_is_and_which_keys_it_answers_to() {
    let (panel, _) = panel();
    assert_eq!(panel.title(), "Session");
    assert!(panel.help().contains("1-6"));
    let keys: Vec<_> = panel
        .shortcuts()
        .into_iter()
        .flat_map(|g| g.shortcuts)
        .collect();
    assert!(
        keys.iter().any(|shortcut| shortcut.keys == "Enter"),
        "{keys:?}"
    );
    assert!(!panel.captures_text());
}

#[test]
fn the_choice_under_the_cursor_is_highlighted_and_numbers_stay_those_of_the_menu() {
    let fake = Fake {
        cannot: vec![Choice::Suspend],
        ..Fake::default()
    };
    let mut panel = SessionPanel::new(fake);
    let jobs = panel.on_open();
    futures_block(finish(&mut panel, jobs));
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let text = terminal.backend().to_string();
    // Hibernate is still the fourth of the menu, though suspend is not offered.
    assert!(text.contains("4  Hibernate"), "{text}");
    assert!(text.contains("1  Lock the screen"), "{text}");
    let buffer = terminal.backend().buffer();
    let reversed = |row: u16| {
        buffer
            .cell((3, row))
            .is_some_and(|cell| cell.modifier.contains(ratatui::style::Modifier::REVERSED))
    };
    assert!(reversed(0));
    assert!(!reversed(1));
}

/// Waits for a future on a runtime of its own, for the tests that are not async.
fn futures_block<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn a_message_that_is_not_ours_is_ignored() {
    let (mut panel, _) = panel();
    panel.apply(Box::new(5_u8));
    assert_eq!(panel.choices.len(), 6);
}

#[test]
fn it_draws_the_list_and_the_question() {
    let (mut panel, _) = panel();
    let screen = |panel: &mut SessionPanel<Fake>| {
        let mut terminal = Terminal::new(TestBackend::new(70, 14)).unwrap();
        terminal.draw(|f| panel.draw(f, f.area())).unwrap();
        terminal.backend().to_string()
    };
    let text = screen(&mut panel);
    for word in [
        "Lock the screen",
        "Log out",
        "Suspend",
        "Hibernate",
        "Reboot",
        "Power off",
    ] {
        assert!(text.contains(word), "{word}: {text}");
    }
    panel.asking = Some(Choice::Reboot);
    assert!(screen(&mut panel).contains("Reboot the machine?"));
    panel.asking = None;
    panel.note = Some("It could not be done: denied".to_owned());
    assert!(screen(&mut panel).contains("denied"));
}
