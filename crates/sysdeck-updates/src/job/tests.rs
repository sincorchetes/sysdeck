use std::time::Duration;

use sysdeck_packagekit::{Info, Progress};
use sysdeck_panel::Update as Told;
use tokio::time::timeout;

use super::*;
use crate::testing::{Fake, finished, id, package, three, update};

const WAIT: Duration = Duration::from_secs(5);

async fn next(told: &mut mpsc::Receiver<Told>) -> Message {
    let update = timeout(WAIT, told.recv()).await.unwrap().unwrap();
    *update.message.downcast::<Message>().unwrap()
}

fn start(fake: &Arc<Fake>) -> (mpsc::Sender<Request>, mpsc::Receiver<Told>) {
    let (requests, request_rx) = mpsc::channel(8);
    let (tx, told) = mpsc::channel(32);
    tokio::spawn(run(fake.clone(), request_rx, Outbox::new(ID, tx)));
    (requests, told)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_tells_what_the_daemon_is_and_then_the_updates() {
    let fake = Arc::new(Fake::new(three()));
    let (requests, mut told) = start(&fake);
    requests.send(Request::Read).await.unwrap();
    assert!(matches!(next(&mut told).await, Message::Daemon(Ok(d)) if d.backend == "dummy"));
    assert!(matches!(next(&mut told).await, Message::Updates(Ok(u)) if u.len() == 3));
    assert_eq!(fake.calls(), ["daemon", "updates"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_daemon_nothing_more_is_asked() {
    let fake = Arc::new(Fake::new(three()));
    *fake.daemon.lock().unwrap() = Err(Error::Unavailable);
    let (requests, mut told) = start(&fake);
    requests.send(Request::Read).await.unwrap();
    assert!(matches!(
        next(&mut told).await,
        Message::Daemon(Err(Error::Unavailable))
    ));
    assert_eq!(fake.calls(), ["daemon"], "the updates were not asked for");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_detail_of_one_update_comes_back_with_its_id() {
    let fake = Arc::new(Fake::new(vec![]));
    let (requests, mut told) = start(&fake);
    requests.send(Request::Detail(id("kernel"))).await.unwrap();
    assert!(matches!(
        next(&mut told).await,
        Message::Detail { id: of, result: Ok(Some(_)) } if of == id("kernel")
    ));
    assert_eq!(fake.calls(), ["detail kernel"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_comes_back_with_the_ids_it_was_asked_for() {
    let fake = Arc::new(Fake::new(vec![]));
    *fake.plan.lock().unwrap() = Ok(vec![package(Info::Updating, "kernel")]);
    let (requests, mut told) = start(&fake);
    requests
        .send(Request::Plan(vec![id("kernel"), id("bash")]))
        .await
        .unwrap();
    let Message::Plan { ids, result } = next(&mut told).await else {
        panic!("a plan was expected");
    };
    assert_eq!(ids, [id("kernel"), id("bash")]);
    assert_eq!(result.unwrap().len(), 1);
    assert_eq!(fake.calls(), ["plan kernel,bash"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_made_as_interactive_and_the_updates_are_read_again_after_it() {
    let fake = Arc::new(Fake::new(vec![update(Info::Normal, "left")]));
    let (requests, mut told) = start(&fake);
    requests
        .send(Request::Apply(vec![id("kernel")]))
        .await
        .unwrap();
    let mut seen = vec![];
    while seen.len() < 3 {
        seen.push(next(&mut told).await);
    }
    assert!(matches!(
        seen[0],
        Message::Event(Event::Progress(Progress {
            status: sysdeck_packagekit::Status::Downloading,
            percent: Some(30)
        }))
    ));
    assert!(matches!(
        &seen[1],
        Message::Done { work: Work::Update, result: Ok(f) } if f.exit == Exit::Success
    ));
    assert!(matches!(&seen[2], Message::Updates(Ok(u)) if u.len() == 1));
    assert_eq!(fake.calls(), ["apply kernel interactive=true", "updates"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_failed_says_so_with_the_words_of_packagekit_and_reads_nothing_again() {
    let fake = Arc::new(Fake::new(vec![]));
    *fake.change.lock().unwrap() = Ok(finished(Exit::Failed, Some("no space left")));
    let (requests, mut told) = start(&fake);
    requests
        .send(Request::Apply(vec![id("kernel")]))
        .await
        .unwrap();
    assert!(matches!(next(&mut told).await, Message::Event(_)));
    let Message::Done { result, .. } = next(&mut told).await else {
        panic!("the end was expected");
    };
    assert_eq!(
        result.unwrap(),
        Finished {
            exit: Exit::Failed,
            error: Some("no space left".into())
        }
    );
    // The next thing asked is answered next: no re-read came in between.
    requests.send(Request::Read).await.unwrap();
    assert!(matches!(next(&mut told).await, Message::Daemon(_)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_is_made_as_interactive_and_ends_with_the_updates_read_again() {
    let fake = Arc::new(Fake::new(three()));
    let (requests, mut told) = start(&fake);
    requests.send(Request::Refresh).await.unwrap();
    assert!(matches!(
        next(&mut told).await,
        Message::Done {
            work: Work::Refresh,
            result: Ok(_)
        }
    ));
    assert!(matches!(next(&mut told).await, Message::Updates(Ok(_))));
    assert_eq!(fake.calls(), ["refresh interactive=true", "updates"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_can_be_cancelled_while_it_runs() {
    let mut fake = Fake::new(vec![]);
    fake.slow = true;
    let fake = Arc::new(fake);
    let (requests, mut told) = start(&fake);
    requests
        .send(Request::Apply(vec![id("kernel")]))
        .await
        .unwrap();
    assert!(matches!(next(&mut told).await, Message::Event(_)));
    requests.send(Request::Cancel).await.unwrap();
    assert!(matches!(
        next(&mut told).await,
        Message::Done { result: Ok(f), .. } if f.exit == Exit::Cancelled
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_when_nothing_runs_does_nothing_and_the_job_ends_with_the_panel() {
    let fake = Arc::new(Fake::new(vec![]));
    let (requests, mut told) = start(&fake);
    requests.send(Request::Cancel).await.unwrap();
    requests.send(Request::Read).await.unwrap();
    assert!(matches!(next(&mut told).await, Message::Daemon(_)));
    drop(requests);
    let _ = next(&mut told).await; // the updates of that read
    let _ = next(&mut told).await; // and what waits for a restart
    assert!(
        timeout(WAIT, told.recv()).await.unwrap().is_none(),
        "the job ended and closed its channel"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_is_interactive_and_unscheduling_tells_what_is_left() {
    let fake = Arc::new(Fake::new(vec![]));
    let (requests, mut told) = start(&fake);
    requests
        .send(Request::Download(vec![id("kernel")]))
        .await
        .unwrap();
    assert!(matches!(
        next(&mut told).await,
        Message::Done {
            work: Work::Offline,
            result: Ok(_)
        }
    ));
    assert!(matches!(next(&mut told).await, Message::Updates(Ok(_))));
    assert!(matches!(next(&mut told).await, Message::Offline(Ok(_))));
    requests.send(Request::Unschedule).await.unwrap();
    assert!(matches!(next(&mut told).await, Message::Offline(Ok(_))));
    assert_eq!(
        fake.calls(),
        ["download kernel interactive=true", "updates", "unschedule"]
    );
}
