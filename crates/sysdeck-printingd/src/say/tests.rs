use std::time::Duration;

use tokio::sync::mpsc;

use super::*;
use crate::{
    rows::{job_row, printer_detail, printer_row},
    state::Reading,
    testing::{job, printer},
};
use sysdeck_ipp::{JobState, PrinterState};

use crate::settings::Titles;

#[derive(Default)]
struct Told(Mutex<Vec<(String, String)>>);

impl Say for Told {
    fn say<'a>(&'a self, summary: &'a str, body: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.0
                .lock()
                .unwrap()
                .push((summary.to_owned(), body.to_owned()));
        })
    }
}

fn reading(state: JobState, why: &[&str]) -> Reading {
    Reading {
        details: vec![printer_detail(
            &printer("Office", PrinterState::Idle, why),
            true,
        )],
        printers: vec![printer_row(
            &printer("Office", PrinterState::Idle, why),
            true,
        )],
        jobs: vec![job_row(&job(1, "u1", "Office", state, &[]))],
    }
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(150)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_ends_after_the_start_is_told_and_what_was_there_is_not() {
    rust_i18n::set_locale("en-US");
    let state = Arc::new(Mutex::new(State::default()));
    let told = Arc::new(Told::default());
    let (send, receive) = mpsc::unbounded_channel();
    tokio::spawn(run(state.clone(), receive, told.clone(), Titles::default()));

    let first = state
        .lock()
        .unwrap()
        .apply(Some(reading(JobState::Processing, &[])));
    send.send(first).unwrap();
    settle().await;
    assert!(told.0.lock().unwrap().is_empty());

    let ended = state
        .lock()
        .unwrap()
        .apply(Some(reading(JobState::Completed, &["media-empty"])));
    send.send(ended).unwrap();
    settle().await;
    let said = told.0.lock().unwrap().clone();
    assert_eq!(said.len(), 2);
    assert!(said.contains(&("Print job finished".into(), "Office".into())));
    assert!(said.contains(&(
        "Printer needs attention".into(),
        "Office · out of paper".into()
    )));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_title_is_told_when_the_user_asked_for_it() {
    rust_i18n::set_locale("en-US");
    let state = Arc::new(Mutex::new(State::default()));
    let told = Arc::new(Told::default());
    let titles = Titles::default();
    titles.set(true);
    let (send, receive) = mpsc::unbounded_channel();
    tokio::spawn(run(state.clone(), receive, told.clone(), titles));
    let first = state
        .lock()
        .unwrap()
        .apply(Some(reading(JobState::Processing, &[])));
    send.send(first).unwrap();
    settle().await;
    let ended = state
        .lock()
        .unwrap()
        .apply(Some(reading(JobState::Completed, &[])));
    send.send(ended).unwrap();
    settle().await;
    assert_eq!(told.0.lock().unwrap()[0].1, "Office · report.pdf");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_choice_made_while_it_runs_is_for_the_next_notice() {
    rust_i18n::set_locale("en-US");
    let state = Arc::new(Mutex::new(State::default()));
    let told = Arc::new(Told::default());
    let titles = Titles::default();
    let (send, receive) = mpsc::unbounded_channel();
    tokio::spawn(run(state.clone(), receive, told.clone(), titles.clone()));
    let first = state
        .lock()
        .unwrap()
        .apply(Some(reading(JobState::Processing, &[])));
    send.send(first).unwrap();
    settle().await;
    titles.set(true);
    let ended = state
        .lock()
        .unwrap()
        .apply(Some(reading(JobState::Completed, &[])));
    send.send(ended).unwrap();
    settle().await;
    assert_eq!(told.0.lock().unwrap()[0].1, "Office · report.pdf");
}
