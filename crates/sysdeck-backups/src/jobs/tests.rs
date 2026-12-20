use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use tokio::{sync::mpsc, time};

use super::*;

#[tokio::test(start_paused = true)]
async fn the_seconds_are_marked_while_a_restore_goes_and_not_after() {
    let live = Arc::new(AtomicBool::new(true));
    let (tx, mut rx) = mpsc::channel(8);
    let task = tokio::spawn(tick(Arc::clone(&live)).into_future(tx));
    time::sleep(Duration::from_millis(1100)).await;
    let first = rx.recv().await.unwrap();
    assert!(
        first
            .message
            .downcast::<Reply>()
            .is_ok_and(|r| matches!(*r, Reply::Tick))
    );
    live.store(false, Ordering::SeqCst);
    time::sleep(Duration::from_secs(3)).await;
    assert!(task.await.is_ok(), "the task ended");
    assert!(rx.try_recv().is_err(), "nothing was marked after the end");
}

#[tokio::test(start_paused = true)]
async fn a_task_whose_panel_is_gone_stops() {
    let live = Arc::new(AtomicBool::new(true));
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    let task = tokio::spawn(tick(live).into_future(tx));
    time::sleep(Duration::from_secs(2)).await;
    assert!(task.await.is_ok());
}
