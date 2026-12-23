use super::*;

#[tokio::test]
async fn a_speed_is_asked_of_the_service_as_a_key_press_and_the_answer_comes_back() {
    let mut running = Running::start(SLOW);
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    assert_eq!(running.calls(), ["set f1 60 true"]);
}

#[tokio::test]
async fn a_held_fan_is_asked_for_again_without_prompting_so_the_lease_does_not_end() {
    let mut running = Running::start(Duration::from_millis(40));
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    for _ in 0..50 {
        if running.calls().iter().any(|c| c == "set f1 60 false") {
            return;
        }
        running.next().await;
    }
    panic!("the fan was not asked for again: {:?}", running.calls());
}

#[tokio::test]
async fn a_hold_that_cannot_be_renewed_is_told_and_not_asked_for_again() {
    let mut running = Running::start(Duration::from_millis(40));
    running.fans.refuse_renewal.store(true, Ordering::Relaxed);
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    assert_eq!(running.answer().await, Err("the machine is too hot".into()));
    let before = running.calls().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(running.calls().len(), before, "it gave up");
}

#[tokio::test]
async fn giving_a_fan_back_stops_the_renewals() {
    let mut running = Running::start(Duration::from_millis(40));
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 60,
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    running
        .commands
        .send(Command::Release { fan: "f1".into() })
        .await
        .unwrap();
    running.answer().await.unwrap();
    let before = running.calls().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(running.calls().len(), before);
    assert!(running.calls().contains(&"release f1".to_owned()));
}

#[tokio::test]
async fn the_job_ends_when_the_panel_or_the_ui_is_gone() {
    let (commands, command_rx) = mpsc::channel(1);
    let (tx, updates) = mpsc::channel(256);
    let source: Arc<dyn Source> = Arc::new(Counting(AtomicUsize::new(0)));
    let task = tokio::spawn(run(
        source,
        Arc::new(Fans::default()),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_millis(10),
        SLOW,
    ));
    drop(commands);
    assert!(timeout(Duration::from_secs(5), task).await.is_ok());
    drop(updates);
}
