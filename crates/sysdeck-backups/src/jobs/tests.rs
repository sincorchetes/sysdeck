use std::sync::{Arc, atomic::AtomicBool};

use tokio::sync::mpsc;

use super::*;
use crate::{
    fake::{Fake, ended, running},
    model::{Delivered, JobState},
};

fn pin() -> Pin {
    Pin {
        snapshot: "a".repeat(64),
        path: "/x".into(),
        id: "b".repeat(64),
        name: "x".into(),
    }
}

fn live() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}

/// Every message of a job that runs to its end, with time that goes by itself. The channel is wide
/// enough that a job that never ends fills it and is seen to hang, not to pass.
async fn messages(fake: &Arc<Fake>, live: &Arc<AtomicBool>, command: Command) -> Vec<Reply> {
    let (tx, mut rx) = mpsc::channel(64);
    let client: Arc<dyn BackupsClient> = fake.clone();
    tokio::time::timeout(
        Duration::from_secs(3600),
        run(client, command, Arc::clone(live)).into_future(tx),
    )
    .await
    .expect("the job ends");
    let mut got = Vec::new();
    while let Ok(update) = rx.try_recv() {
        got.push(*update.message.downcast::<Reply>().unwrap());
    }
    got
}

#[tokio::test(start_paused = true)]
async fn a_restore_is_begun_and_then_asked_about_until_it_ends() {
    let fake = Arc::new(Fake::new());
    fake.say(vec![
        Ok(running(1, 10)),
        Ok(running(2, 20)),
        Ok(ended(JobState::Done(Delivered::default()))),
    ]);
    let got = messages(&fake, &live(), Command::Restore(pin())).await;
    assert_eq!(got.len(), 4, "the job, and three looks");
    assert!(matches!(&got[0], Reply::Started { read: Ok(job), .. } if job == "00000000000000ab"));
    assert!(matches!(&got[1], Reply::Polled { read: Ok(s), .. } if s.files == 1));
    assert!(matches!(&got[3], Reply::Polled { read: Ok(s), .. } if s.ended()));
    assert_eq!(fake.calls.lock().unwrap().len(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_restore_that_is_not_begun_says_why_and_asks_about_nothing() {
    let fake = Arc::new(Fake::new());
    *fake.start.lock().unwrap() = Err(Failure::Busy);
    let got = messages(&fake, &live(), Command::Restore(pin())).await;
    assert_eq!(got.len(), 1);
    assert!(matches!(
        &got[0],
        Reply::Started {
            read: Err(Failure::Busy),
            ..
        }
    ));
    assert_eq!(fake.calls.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn it_stops_asking_when_the_service_does_not_know_the_job() {
    let fake = Arc::new(Fake::new());
    fake.say(vec![Ok(running(1, 1)), Err(Failure::Missing)]);
    let got = messages(&fake, &live(), Command::Restore(pin())).await;
    assert_eq!(got.len(), 3);
    assert!(matches!(
        &got[2],
        Reply::Polled {
            read: Err(Failure::Missing),
            ..
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn a_service_that_cannot_be_asked_is_asked_only_so_many_times_in_a_row() {
    let fake = Arc::new(Fake::new());
    fake.say(vec![Err(Failure::Unavailable)]);
    let got = messages(&fake, &live(), Command::Restore(pin())).await;
    assert_eq!(got.len(), 1 + usize::from(MOST_MISSES));
    assert_eq!(
        fake.calls.lock().unwrap().len(),
        1 + usize::from(MOST_MISSES)
    );
}

#[tokio::test(start_paused = true)]
async fn a_good_answer_forgives_the_bad_ones_before_it() {
    let fake = Arc::new(Fake::new());
    let bad = usize::from(MOST_MISSES) - 1;
    let mut statuses = vec![Err(Failure::Unavailable); bad];
    statuses.push(Ok(running(1, 1)));
    statuses.extend(vec![Err(Failure::Unavailable); bad]);
    statuses.push(Ok(ended(JobState::Cancelled)));
    fake.say(statuses);
    let got = messages(&fake, &live(), Command::Restore(pin())).await;
    assert_eq!(got.len(), 1 + 2 * bad + 2, "it went on to the end");
    assert!(matches!(got.last(), Some(Reply::Polled { read: Ok(s), .. }) if s.ended()));
}

#[tokio::test(start_paused = true)]
async fn it_stops_when_the_panel_does_not_want_it() {
    let fake = Arc::new(Fake::new());
    let live = live();
    live.store(false, Ordering::SeqCst);
    let got = messages(&fake, &live, Command::Restore(pin())).await;
    assert_eq!(
        got.len(),
        1,
        "it was begun, and then it was not asked about"
    );
    assert_eq!(fake.calls.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn it_stops_when_the_panel_is_gone() {
    let fake = Arc::new(Fake::new());
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    let client: Arc<dyn BackupsClient> = fake.clone();
    tokio::time::timeout(
        Duration::from_secs(3600),
        run(client, Command::Restore(pin()), live()).into_future(tx),
    )
    .await
    .expect("it stops when nobody listens");
    assert_eq!(
        fake.calls.lock().unwrap().len(),
        1,
        "it did not ask about it"
    );
}

#[tokio::test(start_paused = true)]
async fn it_is_asked_once_a_second_and_not_before() {
    let fake = Arc::new(Fake::new());
    fake.say(vec![Ok(ended(JobState::Cancelled))]);
    let (tx, mut rx) = mpsc::channel(8);
    let client: Arc<dyn BackupsClient> = fake.clone();
    let task = tokio::spawn(run(client, Command::Restore(pin()), live()).into_future(tx));
    rx.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fake.calls.lock().unwrap().len(), 1, "not yet");
    tokio::time::sleep(Duration::from_millis(600)).await;
    task.await.unwrap();
    assert_eq!(fake.calls.lock().unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_stop_is_one_call_and_says_what_came_of_it() {
    let fake = Arc::new(Fake::new());
    let got = messages(&fake, &live(), Command::Stop("00000000000000ab".into())).await;
    assert!(matches!(&got[0], Reply::Stopped { read: Ok(()), .. }));
    *fake.cancel.lock().unwrap() = Err(Failure::Missing);
    let got = messages(&fake, &live(), Command::Stop("00000000000000ab".into())).await;
    assert!(matches!(
        &got[0],
        Reply::Stopped {
            read: Err(Failure::Missing),
            ..
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn a_question_that_is_not_answered_is_timed_out_and_the_lists_go_through() {
    let slow: Result<(), Failure> = limited(async {
        tokio::time::sleep(Duration::from_secs(3600)).await;
        Ok(())
    })
    .await;
    assert_eq!(slow, Err(Failure::TimedOut));
    let fake = Arc::new(Fake::new());
    let got = messages(&fake, &live(), Command::Snapshots).await;
    assert!(matches!(&got[0], Reply::Snapshots(Ok(_))));
    fake.trees
        .lock()
        .unwrap()
        .insert("/".into(), Ok(crate::fake::listing(vec![])));
    let got = messages(
        &fake,
        &live(),
        Command::Tree {
            snapshot: "s".into(),
            path: "/".into(),
        },
    )
    .await;
    assert!(matches!(&got[0], Reply::Tree { read: Ok(_), .. }));
}
