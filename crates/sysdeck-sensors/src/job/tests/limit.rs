use super::*;

#[tokio::test]
async fn a_limit_is_asked_from_the_key_press_and_never_asked_again() {
    let mut running = Running::start(Duration::from_millis(40));
    running
        .commands
        .send(Command::Limit {
            card: "0000:03:00.0".into(),
            watts: 150,
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    running
        .commands
        .send(Command::Unlimit {
            card: "0000:03:00.0".into(),
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        running.calls(),
        ["limit 0000:03:00.0 150", "unlimit 0000:03:00.0"],
        "a limit has no lease to renew"
    );
}
