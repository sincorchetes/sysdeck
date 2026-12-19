use sysdeck_core::printing_service::JobRow;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::*;
use crate::row::arranged;

fn job(id: u32, state: &str) -> JobRow {
    (
        id,
        format!("urn:uuid:{id}"),
        "Office".into(),
        format!("job {id}"),
        state.into(),
        String::new(),
        1,
        100,
        0,
    )
}

fn window() -> (Window, UnboundedReceiver<Act>) {
    let (acts, wanted) = unbounded_channel();
    (Window::new(acts, || 200), wanted)
}

fn listing(states: &[(u32, &str)]) -> (Window, UnboundedReceiver<Act>) {
    let (mut window, wanted) = window();
    let rows = states.iter().map(|(id, state)| job(*id, state)).collect();
    window.event(Event::Jobs(arranged(rows)));
    (window, wanted)
}

#[test]
fn nothing_is_shown_until_the_service_has_said_something() {
    let (window, _) = window();
    assert!(window.lines().is_none());
}

#[test]
fn the_chosen_job_stays_chosen_when_the_list_changes() {
    let (mut window, _) = listing(&[(1, "pending"), (2, "pending"), (3, "pending")]);
    window.key(Key::Down);
    assert_eq!(window.chosen().unwrap().id, 2);
    window.event(Event::Jobs(arranged(vec![
        job(9, "pending"),
        job(2, "pending"),
        job(1, "pending"),
    ])));
    assert_eq!(window.chosen().unwrap().id, 2);
    window.event(Event::Jobs(arranged(vec![job(7, "pending")])));
    assert_eq!(
        window.chosen().unwrap().id,
        7,
        "the place stays inside the list"
    );
}

#[test]
fn the_keys_move_inside_the_list() {
    let (mut window, _) = listing(&[(1, "pending"), (2, "pending")]);
    window.key(Key::Up);
    assert_eq!(window.selected, 0);
    window.key(Key::Down);
    window.key(Key::Down);
    assert_eq!(window.selected, 1);
}

#[test]
fn an_action_is_asked_with_the_printer_the_id_and_the_uuid_that_are_shown() {
    for (key, action, state) in [
        ('c', Action::Cancel, "pending"),
        ('h', Action::Hold, "pending"),
        ('r', Action::Release, "held"),
        ('p', Action::Retry, "aborted"),
    ] {
        let (mut window, mut wanted) = listing(&[(5, state)]);
        window.key(Key::Char(key));
        let pin = Pin {
            printer: "Office".into(),
            id: 5,
            uuid: "urn:uuid:5".into(),
        };
        assert_eq!(wanted.try_recv().unwrap(), Act::Do(action, pin), "{key}");
    }
}

#[test]
fn an_action_that_does_not_fit_the_job_is_not_asked() {
    let (mut window, mut wanted) = listing(&[(5, "completed")]);
    window.key(Key::Char('c'));
    window.key(Key::Char('h'));
    assert!(wanted.try_recv().is_err());
    assert_eq!(window.said, Some(Said::NotForThis));
    window.key(Key::Down);
    assert_eq!(window.said, None, "the next key clears what was said");
}

#[test]
fn the_list_is_not_refreshed_by_an_action_but_by_what_the_service_says_after() {
    let (mut window, _) = listing(&[(5, "pending")]);
    window.key(Key::Char('c'));
    assert_eq!(window.chosen().unwrap().state, "pending");
    window.event(Event::Answered(Answer::Done(Action::Cancel)));
    assert_eq!(window.chosen().unwrap().state, "pending");
    assert_eq!(
        window.said,
        Some(Said::Answered(Answer::Done(Action::Cancel)))
    );
    window.event(Event::Jobs(arranged(vec![job(5, "canceled")])));
    assert_eq!(window.chosen().unwrap().state, "canceled");
}

#[test]
fn escape_closes_and_leaves_nothing_of_the_jobs() {
    let (mut window, mut wanted) = listing(&[(5, "pending")]);
    window.key(Key::Escape);
    assert!(window.lines().is_none());
    assert!(window.rows.is_empty());
    assert_eq!(wanted.try_recv().unwrap(), Act::Quit);
}

#[test]
fn a_service_that_is_missing_or_cups_that_is_down_is_told_and_only_escape_works() {
    for event in [Event::Missing, Event::CupsDown] {
        let (mut window, mut wanted) = listing(&[(5, "pending")]);
        window.event(event);
        assert!(window.rows.is_empty());
        assert!(window.lines().is_some());
        assert!(!window.key(Key::Char('c')));
        assert!(wanted.try_recv().is_err());
        window.key(Key::Escape);
        assert_eq!(wanted.try_recv().unwrap(), Act::Quit);
    }
}

#[test]
fn the_jobs_come_back_when_the_service_does() {
    let (mut window, _) = listing(&[(5, "pending")]);
    window.event(Event::Missing);
    window.event(Event::Jobs(arranged(vec![job(6, "pending")])));
    assert_eq!(window.chosen().unwrap().id, 6);
    assert_eq!(window.phase, Phase::Listing);
}

#[test]
fn up_goes_back_up_the_list() {
    let (mut window, _) = listing(&[(1, "pending"), (2, "pending"), (3, "pending")]);
    window.key(Key::Down);
    window.key(Key::Down);
    window.key(Key::Up);
    assert_eq!(window.chosen().unwrap().id, 2);
}
