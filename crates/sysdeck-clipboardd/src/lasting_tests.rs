use std::time::Duration;

use super::*;

/// Waits for `quit`, but not for ever: a test that hangs says nothing.
async fn woken(quit: &Notify) -> bool {
    tokio::time::timeout(Duration::from_secs(10), quit.notified())
        .await
        .is_ok()
}

#[tokio::test]
async fn a_follow_that_fails_wakes_the_service_and_is_a_loss() {
    let quit = Arc::new(Notify::new());
    let lost = keep_following(|| Err("Broken pipe".into()), quit.clone());
    assert!(woken(&quit).await);
    assert!(lost.happened());
}

#[tokio::test]
async fn a_follow_that_ends_by_itself_is_a_loss_too() {
    let quit = Arc::new(Notify::new());
    let lost = keep_following(|| Ok(()), quit.clone());
    assert!(woken(&quit).await);
    assert!(lost.happened());
}

#[tokio::test]
async fn a_follow_that_goes_on_is_not_a_loss() {
    let quit = Arc::new(Notify::new());
    let (stop, hold) = std::sync::mpsc::channel::<()>();
    let lost = keep_following(
        move || {
            let _ = hold.recv();
            Ok(())
        },
        quit.clone(),
    );
    assert!(!lost.happened());
    assert!(
        tokio::time::timeout(Duration::from_millis(100), quit.notified())
            .await
            .is_err()
    );
    drop(stop);
    assert!(woken(&quit).await);
}
