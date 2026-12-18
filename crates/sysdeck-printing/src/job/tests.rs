use sysdeck_panel::Visibility;
use tokio::{
    sync::mpsc,
    time::{Instant, sleep},
};

use super::*;
use crate::fixtures::{Fake, job};

fn fake() -> Arc<Fake> {
    Arc::new(Fake::with_jobs(vec![job(
        1,
        sysdeck_ipp::JobState::Pending,
    )]))
}

#[tokio::test]
async fn an_ask_reads_once_and_reports_tagged_with_the_panel() {
    let fake = fake();
    let (tx, mut rx) = mpsc::channel(4);
    ask(fake.clone(), Request::Jobs).into_future(tx).await;
    let update = rx.recv().await.unwrap();
    assert_eq!(update.panel, ID);
    let reply = update.message.downcast::<Reply>().unwrap();
    assert!(matches!(*reply, Reply::Jobs(Ok(jobs)) if jobs.len() == 1));
    assert_eq!(fake.reads(), 1);
    assert!(rx.recv().await.is_none());
}

#[tokio::test(start_paused = true)]
async fn the_queue_is_read_every_three_seconds_and_only_while_the_panel_is_shown() {
    let fake = fake();
    let shown = Visibility::default();
    let (tx, mut rx) = mpsc::channel(16);
    let backend: Arc<dyn PrintBackend> = fake.clone();
    tokio::spawn(poll(backend, Request::Jobs, JOBS_EVERY).into_future_in(tx, &shown));

    sleep(Duration::from_secs(60)).await;
    assert_eq!(fake.reads(), 0, "nothing is read while the panel is hidden");

    shown.show_only(Some(ID));
    rx.recv().await.unwrap();
    let first = Instant::now();
    assert_eq!(fake.reads(), 1);

    sleep(Duration::from_millis(2900)).await;
    assert_eq!(fake.reads(), 1, "not before the interval");
    rx.recv().await.unwrap();
    assert_eq!(first.elapsed(), JOBS_EVERY);
    assert_eq!(fake.reads(), 2);

    shown.show_only(None);
    sleep(Duration::from_secs(60)).await;
    assert_eq!(fake.reads(), 2, "it rests again when the panel is hidden");

    shown.show_only(Some(ID));
    rx.recv().await.unwrap();
    assert_eq!(fake.reads(), 3);
}

#[tokio::test(start_paused = true)]
async fn the_printers_have_their_own_slower_pace() {
    assert_eq!(JOBS_EVERY, Duration::from_secs(3));
    assert_eq!(PRINTERS_EVERY, Duration::from_secs(10));
    let fake = fake();
    let (tx, mut rx) = mpsc::channel(16);
    let backend: Arc<dyn PrintBackend> = fake.clone();
    tokio::spawn(poll(backend, Request::Printers, PRINTERS_EVERY).into_future(tx));
    rx.recv().await.unwrap();
    let first = Instant::now();
    rx.recv().await.unwrap();
    assert_eq!(first.elapsed(), PRINTERS_EVERY);
}

#[tokio::test(start_paused = true)]
async fn a_poll_stops_when_nobody_listens() {
    let fake = fake();
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    let backend: Arc<dyn PrintBackend> = fake.clone();
    poll(backend, Request::Jobs, JOBS_EVERY)
        .into_future(tx)
        .await;
    assert_eq!(fake.reads(), 1);
}
