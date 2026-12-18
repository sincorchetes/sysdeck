use std::{sync::atomic::Ordering, time::Duration};

use super::*;
use crate::testing::Fake;

const FAST: Lease = Lease {
    length: Duration::from_millis(40),
    retry: Duration::from_millis(10),
};

async fn after(wait: Duration, fake: &Fake, enough: impl Fn(&Fake) -> bool) -> bool {
    let end = tokio::time::Instant::now() + wait;
    while tokio::time::Instant::now() < end {
        if enough(fake) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn it_asks_once_and_renews_while_cupsd_remembers() {
    let fake = Arc::new(Fake::default());
    let task = tokio::spawn(keep(fake.clone(), FAST, Current::default()));
    assert!(
        after(Duration::from_secs(5), &fake, |f| f
            .renewed
            .load(Ordering::SeqCst)
            >= 3)
        .await
    );
    assert_eq!(fake.subscribed.load(Ordering::SeqCst), 1);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_asks_again_when_cupsd_forgot_the_subscription() {
    let fake = Arc::new(Fake::default());
    fake.forgets_subscription.store(true, Ordering::SeqCst);
    let task = tokio::spawn(keep(fake.clone(), FAST, Current::default()));
    assert!(
        after(Duration::from_secs(5), &fake, |f| f
            .subscribed
            .load(Ordering::SeqCst)
            >= 3)
        .await
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_tries_again_after_a_refusal_and_never_renews_what_it_does_not_have() {
    let fake = Arc::new(Fake::default());
    fake.refuses_subscription.store(true, Ordering::SeqCst);
    let task = tokio::spawn(keep(fake.clone(), FAST, Current::default()));
    assert!(
        after(Duration::from_secs(5), &fake, |f| f
            .subscribed
            .load(Ordering::SeqCst)
            >= 3)
        .await
    );
    assert_eq!(fake.renewed.load(Ordering::SeqCst), 0);
    fake.refuses_subscription.store(false, Ordering::SeqCst);
    assert!(
        after(Duration::from_secs(5), &fake, |f| f
            .renewed
            .load(Ordering::SeqCst)
            >= 1)
        .await
    );
    task.abort();
}

#[test]
fn the_lease_is_an_hour_and_a_refusal_is_asked_again_in_a_minute() {
    let lease = Lease::default();
    assert_eq!(
        (lease.length, lease.retry),
        (Duration::from_secs(3600), Duration::from_secs(60))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn it_renews_at_half_the_lease_not_before_and_not_much_after() {
    let fake = Arc::new(Fake::default());
    let lease = Lease {
        length: Duration::from_secs(1),
        retry: Duration::from_millis(10),
    };
    let task = tokio::spawn(keep(fake.clone(), lease, Current::default()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.renewed.load(Ordering::SeqCst), 0);
    assert!(
        after(Duration::from_millis(1300), &fake, |f| f
            .renewed
            .load(Ordering::SeqCst)
            >= 1)
        .await
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_subscription_that_is_alive_is_cancelled_once_and_then_none() {
    let fake = Arc::new(Fake::default());
    let current = Current::default();
    let task = tokio::spawn(keep(fake.clone(), FAST, current.clone()));
    assert!(
        after(Duration::from_secs(5), &fake, |f| f
            .subscribed
            .load(Ordering::SeqCst)
            >= 1)
        .await
    );
    task.abort();
    cancel(fake.clone(), &current).await;
    cancel(fake.clone(), &current).await;
    assert_eq!(*fake.cancelled.lock().unwrap(), [7]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_subscription_is_not_cancelled() {
    let fake = Arc::new(Fake::default());
    cancel(fake.clone(), &Current::default()).await;
    assert!(fake.cancelled.lock().unwrap().is_empty());
}
