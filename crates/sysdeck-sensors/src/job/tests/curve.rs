use super::*;

/// A source whose temperature is set by the test.
struct Hot(Mutex<f64>);

impl Source for Hot {
    fn read(&self) -> Snapshot {
        Snapshot {
            sensors: vec![Sensor {
                id: "t".into(),
                chip: "c".into(),
                label: "t".into(),
                kind: Kind::Temperature,
                value: *self.0.lock().unwrap(),
                high: None,
                critical: None,
            }],
            fans: vec![],
            scheduler: None,
            sleeping: vec![],
            cards: vec![],
        }
    }
}

fn running_hot(degrees: f64) -> (Running, Arc<Hot>) {
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, updates) = mpsc::channel(256);
    let fans = Arc::new(Fans::default());
    let source = Arc::new(Hot(Mutex::new(degrees)));
    let reader: Arc<dyn Source> = source.clone();
    tokio::spawn(run(
        reader,
        fans.clone(),
        command_rx,
        Outbox::new(ID, tx),
        Duration::from_millis(20),
        SLOW,
    ));
    (
        Running {
            commands,
            updates,
            fans,
        },
        source,
    )
}

#[tokio::test]
async fn a_curve_sets_the_speed_for_the_temperature_with_a_key_press_and_follows_it_quietly() {
    let (mut running, source) = running_hot(60.0);
    // Let a reading come, so that a temperature is known.
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "balanced".into(),
        })
        .await
        .unwrap();
    assert_eq!(running.answer().await, Ok(()));
    assert_eq!(
        running.calls()[0],
        "set f1 55 true",
        "{:?}",
        running.calls()
    );
    *source.0.lock().unwrap() = 75.0;
    for _ in 0..100 {
        if running.calls().iter().any(|c| c == "set f1 85 false") {
            return;
        }
        running.next().await;
    }
    panic!(
        "the fan did not follow the temperature: {:?}",
        running.calls()
    );
}

#[tokio::test]
async fn the_job_says_which_fans_follow_which_curve_and_a_speed_or_a_release_ends_it() {
    let (mut running, _) = running_hot(50.0);
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "quiet".into(),
        })
        .await
        .unwrap();
    loop {
        if let Message::Following(now) = running.next().await {
            assert_eq!(now, [("f1".to_owned(), "quiet".to_owned())]);
            break;
        }
    }
    running
        .commands
        .send(Command::Speed {
            fan: "f1".into(),
            percent: 70,
        })
        .await
        .unwrap();
    loop {
        if let Message::Following(now) = running.next().await {
            assert!(now.is_empty(), "a speed by hand ends the curve");
            break;
        }
    }
}

#[tokio::test]
async fn a_curve_that_is_not_one_of_ours_or_with_no_temperature_known_is_refused() {
    let (commands, command_rx) = mpsc::channel(8);
    let (tx, updates) = mpsc::channel(256);
    let fans = Arc::new(Fans::default());
    let source: Arc<dyn Source> = Arc::new(Counting(AtomicUsize::new(0)));
    tokio::spawn(run(
        source,
        fans.clone(),
        command_rx,
        Outbox::new(ID, tx),
        SLOW,
        SLOW,
    ));
    let mut running = Running {
        commands,
        updates,
        fans,
    };
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "turbo".into(),
        })
        .await
        .unwrap();
    assert!(running.answer().await.unwrap_err().contains("not a curve"));
    assert!(running.calls().is_empty());
}

#[tokio::test]
async fn a_curve_whose_speed_cannot_be_asked_for_any_more_is_given_up_and_told() {
    let (mut running, source) = running_hot(50.0);
    running.next().await;
    running
        .commands
        .send(Command::Curve {
            fan: "f1".into(),
            preset: "balanced".into(),
        })
        .await
        .unwrap();
    running.answer().await.unwrap();
    running.fans.refuse_renewal.store(true, Ordering::Relaxed);
    *source.0.lock().unwrap() = 80.0;
    let (mut told, mut ended) = (false, false);
    for _ in 0..100 {
        match running.next().await {
            Message::Done(Err(reason)) => {
                assert_eq!(reason, "the machine is too hot");
                told = true;
            }
            Message::Following(now) if now.is_empty() => ended = true,
            _ => {}
        }
        if told && ended {
            break;
        }
    }
    assert!(told && ended, "it was told and it stopped following");
}
