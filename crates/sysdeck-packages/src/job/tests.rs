use std::{sync::Arc, time::Duration};

use sysdeck_packagekit::{Change, Exit, Info};
use sysdeck_panel::Update;
use tokio::time::timeout;

use super::*;
use crate::testing::{Fake, act, package};

async fn next(told: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(Duration::from_secs(5), told.recv())
        .await
        .unwrap()
        .unwrap();
    *update.message.downcast::<Message>().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_request_is_answered_and_a_change_is_made_as_asked_by_a_key() {
    let fake = Arc::new(Fake::default());
    let (requests, receiver) = mpsc::channel(8);
    let (tx, mut told) = mpsc::channel(32);
    tokio::spawn(run(fake.clone(), receiver, Outbox::new(ID, tx)));
    let id = package(Info::Installed, "bash", "5.2").id;
    let change = Change::Remove(vec![id.clone()]);
    for request in [
        Request::Daemon,
        Request::List(Query::Installed),
        Request::About(id),
        Request::Cancel,
        Request::Plan(act(&change)),
        Request::Apply(act(&change)),
    ] {
        requests.send(request).await.unwrap();
    }
    assert!(matches!(next(&mut told).await, Message::Daemon(Ok(_))));
    assert!(matches!(
        next(&mut told).await,
        Message::List { result: Ok(_), .. }
    ));
    assert!(matches!(
        next(&mut told).await,
        Message::About { result: Ok(_), .. }
    ));
    assert!(matches!(
        next(&mut told).await,
        Message::Plan { result: Ok(_), .. }
    ));
    let Message::Done(Ok(finished)) = next(&mut told).await else {
        panic!("the end of the change was expected");
    };
    assert_eq!(finished.exit, Exit::Success);
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            "daemon",
            "list Installed",
            "about bash",
            "plan Removing bash",
            "apply Removing bash interactive=true"
        ]
    );
}
