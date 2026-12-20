use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::tests::{asking, begin, entry, fake, key, opened, pump, screen, snapshot};
use crate::{
    fake::{ended, listing, running},
    model::{Delivered, Failure, JobState, Kind},
};

#[tokio::test(start_paused = true)]
async fn every_failure_of_beginning_a_restore_is_said_in_words_and_frees_the_panel() {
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
        Failure::Denied,
    ] {
        let fake = fake();
        *fake.start.lock().unwrap() = Err(failure);
        let mut panel = asking(&fake).await;
        let mut rx = begin(&mut panel);
        pump(&mut panel, &mut rx, 1).await;
        let seen = screen(&mut panel);
        let words = crate::text::failure(failure);
        assert!(
            seen.contains(&words[..40.min(words.len())]),
            "{failure:?}: {seen}"
        );
        assert!(panel.browser.running.is_none(), "{failure:?}");
        assert_eq!(
            fake.calls.lock().unwrap().len(),
            3,
            "{failure:?}: the lists and the beginning, and nothing asked about"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn polkit_saying_no_leaves_the_panel_free_to_ask_again() {
    let fake = fake();
    *fake.start.lock().unwrap() = Err(Failure::Denied);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 1).await;
    assert!(screen(&mut panel).contains("Not authorized, or the password question was closed"));
    *fake.start.lock().unwrap() = Ok("00000000000000cd".into());
    fake.say(vec![Ok(ended(JobState::Done(Delivered::default())))]);
    key(&mut panel, KeyCode::Char('r')).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 2).await;
    assert_eq!(fake.started.lock().unwrap().len(), 2, "it was asked again");
    assert!(screen(&mut panel).contains("Restored"));
}

#[tokio::test(start_paused = true)]
async fn a_restore_that_fails_after_it_began_says_the_word_of_the_service() {
    let fake = fake();
    fake.say(vec![
        Ok(running(1, 1)),
        Ok(ended(JobState::Failed(Failure::NoSpace))),
    ]);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 3).await;
    assert!(screen(&mut panel).contains("not enough room"));
    assert!(panel.browser.running.is_none());
}

#[tokio::test(start_paused = true)]
async fn while_a_restore_goes_another_is_not_asked() {
    let fake = fake();
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 1).await;
    assert!(screen(&mut panel).contains("Restoring \"my notes.txt\""));
    key(&mut panel, KeyCode::Char('r')).await;
    assert!(screen(&mut panel).contains("A restore is going"));
    assert!(!panel.captures_text());
    assert_eq!(fake.started.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn x_stops_it_says_stopping_and_then_says_it_stopped() {
    let fake = fake();
    fake.say(vec![
        Ok(running(1, 1)),
        Ok(ended(JobState::Cancelling)).map(|mut s| {
            s.files = 2;
            s
        }),
        Ok(ended(JobState::Cancelled)),
    ]);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 1).await;
    assert_eq!(
        key(&mut panel, KeyCode::Char('x')).await,
        1,
        "one call to the service"
    );
    assert!(screen(&mut panel).contains("Stopping \"my notes.txt\""));
    assert_eq!(
        key(&mut panel, KeyCode::Char('x')).await,
        0,
        "one stop for each restore"
    );
    pump(&mut panel, &mut rx, 3).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("Stopped \"my notes.txt\". Nothing was delivered."),
        "{seen}"
    );
    assert!(panel.browser.running.is_none());
    assert!(
        fake.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("cancel "))
    );
}

#[tokio::test(start_paused = true)]
async fn a_stop_that_the_class_does_not_confirm_is_said_as_it_is() {
    let fake = fake();
    fake.say(vec![
        Ok(running(1, 1)),
        Ok(ended(JobState::Failed(Failure::Failed))),
    ]);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 1).await;
    key(&mut panel, KeyCode::Char('x')).await;
    pump(&mut panel, &mut rx, 3).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("did not say in time that it had ended"),
        "{seen}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_restore_that_failed_without_being_stopped_is_a_failure_and_not_unconfirmed() {
    let fake = fake();
    fake.say(vec![Ok(ended(JobState::Failed(Failure::Failed)))]);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 2).await;
    let seen = screen(&mut panel);
    assert!(seen.contains("The restore failed"), "{seen}");
    assert!(!seen.contains("did not say in time"));
}

#[tokio::test(start_paused = true)]
async fn x_before_the_job_is_known_waits_and_x_with_nothing_going_does_nothing() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    assert_eq!(key(&mut panel, KeyCode::Char('x')).await, 0);
    key(&mut panel, KeyCode::Enter).await;
    key(&mut panel, KeyCode::Down).await;
    key(&mut panel, KeyCode::Char('r')).await;
    let _rx = begin(&mut panel);
    assert_eq!(key(&mut panel, KeyCode::Char('x')).await, 0);
    assert!(screen(&mut panel).contains("just beginning"));
}

#[tokio::test(start_paused = true)]
async fn a_service_that_forgets_the_job_says_where_to_look() {
    let fake = fake();
    fake.say(vec![Ok(running(1, 1)), Err(Failure::Missing)]);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 3).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("does not know the restore") && seen.contains("restore folder"),
        "{seen}"
    );
    assert!(panel.browser.running.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_service_that_cannot_be_asked_is_given_up_on_after_a_few_tries() {
    let fake = fake();
    fake.say(vec![Ok(running(1, 1)), Err(Failure::Unavailable)]);
    let mut panel = asking(&fake).await;
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 12).await;
    assert!(panel.browser.running.is_none());
    assert!(screen(&mut panel).contains("backup service is not available"));
    let asked = fake.calls.lock().unwrap().len();
    pump(&mut panel, &mut rx, 5).await;
    assert_eq!(
        fake.calls.lock().unwrap().len(),
        asked,
        "nothing is asked after that"
    );
}

#[tokio::test(start_paused = true)]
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

#[tokio::test(start_paused = true)]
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

#[tokio::test(start_paused = true)]
async fn the_sidebar_keys_are_not_the_panels_and_other_messages_are_ignored() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    assert!(panel.handle_key(KeyCode::Enter, Focus::Sidebar).is_empty());
    panel.apply(Box::new(7_u8));
    assert!(screen(&mut panel).contains("thehost"));
}

#[tokio::test(start_paused = true)]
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
