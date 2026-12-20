use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::tests::{entry, fake, key, opened, screen, snapshot};
use crate::{
    fake::listing,
    model::{Delivered, Failure, Kind},
};

#[tokio::test]
async fn polkit_saying_no_leaves_the_panel_free_to_go_on() {
    let fake = fake();
    *fake.restore.lock().unwrap() = Err(Failure::Denied);
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::Down).await;
    key(&mut panel, KeyCode::Char('r')).await;
    key(&mut panel, KeyCode::Char('y')).await;
    assert!(screen(&mut panel).contains("Not authorized, or the password question was closed"));
    assert!(panel.browser.running.is_none());
    *fake.restore.lock().unwrap() = Ok(Delivered::default());
    key(&mut panel, KeyCode::Char('r')).await;
    key(&mut panel, KeyCode::Char('y')).await;
    assert_eq!(
        fake.restored.lock().unwrap().len(),
        2,
        "it can be asked again"
    );
}

#[tokio::test]
async fn every_failure_of_a_restore_is_said_in_words_and_frees_the_panel() {
    for failure in [
        Failure::Refused,
        Failure::Changed,
        Failure::Missing,
        Failure::Limit,
        Failure::NoSpace,
        Failure::Busy,
        Failure::Failed,
        Failure::Unavailable,
        Failure::TimedOut,
    ] {
        let fake = fake();
        *fake.restore.lock().unwrap() = Err(failure);
        let mut panel = opened(&fake).await;
        key(&mut panel, KeyCode::Enter).await;
        key(&mut panel, KeyCode::Down).await;
        key(&mut panel, KeyCode::Char('r')).await;
        key(&mut panel, KeyCode::Char('y')).await;
        let seen = screen(&mut panel);
        let words = crate::text::failure(failure);
        assert!(
            seen.contains(&words[..40.min(words.len())]),
            "{failure:?}: {seen}"
        );
        assert!(panel.browser.running.is_none());
    }
}

#[tokio::test]
async fn while_a_restore_goes_another_is_not_asked() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::Down).await;
    key(&mut panel, KeyCode::Char('r')).await;
    let jobs = panel.handle_key(KeyCode::Char('y'), Focus::Work);
    assert_eq!(jobs.len(), 2);
    assert!(screen(&mut panel).contains("Restoring \"my notes.txt\""));
    key(&mut panel, KeyCode::Char('r')).await;
    assert!(screen(&mut panel).contains("A restore is going"));
    assert!(!panel.captures_text());
}

#[tokio::test]
async fn a_service_that_is_not_there_is_said_once_and_asked_again_only_by_the_person() {
    let fake = fake();
    *fake.snapshots.lock().unwrap() = Err(Failure::Unavailable);
    let mut panel = opened(&fake).await;
    assert!(screen(&mut panel).contains("The backup service is not available"));
    assert_eq!(
        fake.calls.lock().unwrap().len(),
        1,
        "nothing asks again by itself"
    );
    *fake.snapshots.lock().unwrap() = Ok(listing(vec![snapshot()]));
    assert_eq!(key(&mut panel, KeyCode::F(5)).await, 1);
    assert!(screen(&mut panel).contains("thehost"));
}

#[tokio::test]
async fn the_lists_say_what_they_leave_out() {
    let fake = fake();
    let mut cut = listing(vec![snapshot()]);
    cut.truncated = true;
    *fake.snapshots.lock().unwrap() = Ok(cut);
    let mut hidden = listing(vec![entry(Kind::File, "a", "f")]);
    hidden.hidden = 4;
    fake.trees.lock().unwrap().insert("/".into(), Ok(hidden));
    let mut panel = opened(&fake).await;
    assert!(screen(&mut panel).contains("Only the newest 1 snapshots are listed"));
    key(&mut panel, KeyCode::Enter).await;
    assert!(screen(&mut panel).contains("4 entries are not listed"));
}

#[tokio::test]
async fn the_sidebar_keys_are_not_the_panels_and_other_messages_are_ignored() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    assert!(panel.handle_key(KeyCode::Enter, Focus::Sidebar).is_empty());
    panel.apply(Box::new(7_u8));
    assert!(screen(&mut panel).contains("thehost"));
}

#[tokio::test]
async fn nothing_to_restore_is_said_and_asks_no_question() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Char('r')).await;
    assert!(screen(&mut panel).contains("Open a snapshot first"));
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::End).await;
    key(&mut panel, KeyCode::Char('r')).await;
    assert!(screen(&mut panel).contains("nothing to restore here"));
    assert!(!panel.captures_text());
}
