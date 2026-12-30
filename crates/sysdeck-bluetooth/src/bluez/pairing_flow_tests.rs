//! Pairing against a BlueZ that asks the agent of whoever starts it, on a private bus.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_panel::Outbox;
use tokio::sync::mpsc;

use super::*;
use crate::{
    agent::{Agent, Answer, Ask, PATH},
    fake::{ADAPTER, Fake, NEW, Scenario},
    job::Message,
};

const WAIT: Duration = Duration::from_secs(5);

/// What the user was asked, in order, as the panel would have seen it.
type Asked = Arc<Mutex<Vec<Ask>>>;

/// Serves the agent on the client's connection, with a user who answers every question
/// with `answer`, or never answers when it is `None`. `wait` is how long a question
/// waits for the user.
async fn serve(bluez: &Bluez, answer: Option<Answer>, wait: Duration) -> Asked {
    let (tx, mut rx) = mpsc::channel(16);
    let pairing = Arc::clone(&bluez.pairing);
    let agent = Agent::waiting(Outbox::new("bluetooth", tx), wait, pairing);
    bluez
        .connection
        .object_server()
        .at(PATH, agent)
        .await
        .unwrap();
    let asked = Asked::default();
    let seen = Arc::clone(&asked);
    tokio::spawn(async move {
        // Questions nobody answers stay open, as they do with the user looking away.
        let mut unanswered = Vec::new();
        while let Some(update) = rx.recv().await {
            let Ok(message) = update.message.downcast::<Message>() else {
                continue;
            };
            let Message::Ask(request) = *message else {
                continue;
            };
            match (request.reply, answer.clone()) {
                (Some(reply), Some(answer)) => {
                    let _ = reply.send(answer);
                }
                (Some(reply), None) => unanswered.push(reply),
                (None, _) => {}
            }
            seen.lock().unwrap().push(request.ask);
        }
    });
    asked
}

fn pair(device: &str) -> Command {
    Command::Pair {
        device: device.into(),
    }
}

async fn paired_with(scenario: Scenario, answer: Answer) -> (Fake, Result<(), String>, Asked) {
    let fake = Fake::pairing(None, scenario).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let asked = serve(&bluez, Some(answer), WAIT).await;
    let result = bluez.run(&pair(NEW)).await;
    (fake, result, asked)
}

async fn gadget(fake: &Fake) -> crate::model::Device {
    let bluez = Bluez::new(fake.bus.connect().await);
    let snapshot = bluez.snapshot().await.unwrap();
    snapshot
        .devices
        .into_iter()
        .find(|d| d.path == NEW)
        .unwrap()
}

#[tokio::test]
async fn confirming_the_number_pairs_and_trusts_the_device() {
    let (fake, result, asked) = paired_with(Scenario::Confirm(123_456), Answer::Yes).await;
    assert_eq!(result, Ok(()));
    let device = gadget(&fake).await;
    assert!(device.paired && device.trusted);
    assert_eq!(
        fake.log(),
        [
            "RegisterAgent /org/sysdeck/bluetooth/agent KeyboardDisplay",
            "Pair",
            "RequestConfirmation 123456",
            "Trusted true",
            "UnregisterAgent /org/sysdeck/bluetooth/agent"
        ]
    );
    let asked = asked.lock().unwrap();
    assert!(matches!(&asked[..], [Ask::Confirm { device, passkey: 123_456 }] if device == NEW));
}

#[tokio::test]
async fn the_agent_is_registered_with_everything_it_can_do_and_forgotten_after() {
    let (fake, _, _) = paired_with(Scenario::Confirm(1), Answer::Yes).await;
    let registered = format!("RegisterAgent {PATH} KeyboardDisplay");
    assert!(fake.log().contains(&registered));
    assert_eq!(fake.agent(), None, "BlueZ asks it nothing more");
}

#[tokio::test]
async fn a_question_that_is_not_from_bluez_or_not_of_the_pairing_is_refused() {
    let fake = Fake::pairing(None, Scenario::Confirm(1)).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let asked = serve(&bluez, Some(Answer::Pin("1234".into())), WAIT).await;
    let us = bluez.connection.unique_name().unwrap().to_string();
    let ask_from = |caller: zbus::Connection, device: &'static str| {
        let us = us.clone();
        async move {
            let agent = Proxy::new(&caller, us, PATH, "org.bluez.Agent1")
                .await
                .unwrap();
            let device = ObjectPath::try_from(device).unwrap();
            agent
                .call::<_, _, String>("RequestPinCode", &(device,))
                .await
        }
    };
    // Not BlueZ, while it pairs or not.
    let stranger = fake.bus.connect().await;
    bluez.set_pairing(Some(NEW));
    assert!(ask_from(stranger.clone(), NEW).await.is_err());
    // BlueZ, but of no pairing, or of another device.
    let as_bluez = fake.connection();
    bluez.set_pairing(None);
    assert!(ask_from(as_bluez.clone(), NEW).await.is_err());
    bluez.set_pairing(Some("/org/bluez/hci0/dev_00_00_00_00_00_09"));
    assert!(ask_from(as_bluez.clone(), NEW).await.is_err());
    assert!(
        asked.lock().unwrap().is_empty(),
        "the user was asked nothing"
    );
    // BlueZ, of the pairing going on.
    bluez.set_pairing(Some(NEW));
    assert_eq!(ask_from(as_bluez, NEW).await.unwrap(), "1234");
}

#[tokio::test]
async fn refusing_the_number_stops_the_pairing_and_trusts_nothing() {
    let (fake, result, _) = paired_with(Scenario::Confirm(1), Answer::No).await;
    assert_eq!(result, Err("Authentication Rejected".to_owned()));
    let device = gadget(&fake).await;
    assert!(!device.paired && !device.trusted);
    assert!(!fake.log().iter().any(|line| line.starts_with("Trusted")));
}

#[tokio::test]
async fn a_pin_typed_by_the_user_reaches_bluez() {
    let (fake, result, asked) = paired_with(Scenario::Pin, Answer::Pin("0000".into())).await;
    assert_eq!(result, Ok(()));
    assert!(fake.log().contains(&"Pin 0000".to_owned()));
    assert!(matches!(&asked.lock().unwrap()[..], [Ask::Pin { .. }]));
    assert!(gadget(&fake).await.paired);
}

#[tokio::test]
async fn a_passkey_typed_by_the_user_reaches_bluez() {
    let (fake, result, _) = paired_with(Scenario::Passkey, Answer::Passkey(42)).await;
    assert_eq!(result, Ok(()));
    assert!(fake.log().contains(&"Passkey 42".to_owned()));
}

#[tokio::test]
async fn a_bad_answer_is_refused_before_it_reaches_bluez() {
    let (fake, result, _) = paired_with(Scenario::Pin, Answer::Pin(String::new())).await;
    assert_eq!(result, Err("Authentication Rejected".to_owned()));
    assert!(!gadget(&fake).await.paired);
    let (_, result, _) = paired_with(Scenario::Passkey, Answer::Passkey(1_000_000)).await;
    assert_eq!(result, Err("Authentication Rejected".to_owned()));
}

#[tokio::test]
async fn authorizing_the_device_pairs_it() {
    let (fake, result, asked) = paired_with(Scenario::Authorize, Answer::Yes).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(
        &asked.lock().unwrap()[..],
        [Ask::Authorize { .. }]
    ));
    assert!(gadget(&fake).await.paired);
}

#[tokio::test]
async fn a_code_for_the_user_to_type_on_the_device_is_shown_while_it_pairs() {
    let (fake, result, asked) = paired_with(Scenario::ShowPasskey(4821), Answer::Yes).await;
    assert_eq!(result, Ok(()));
    assert!(gadget(&fake).await.paired);
    let asked = asked.lock().unwrap();
    assert!(matches!(
        &asked[..],
        [Ask::ShowPasskey {
            passkey: 4821,
            entered: 0,
            ..
        }]
    ));
}

#[tokio::test]
async fn with_nobody_to_answer_the_pairing_is_refused_and_the_question_taken_down() {
    let fake = Fake::pairing(None, Scenario::Confirm(7)).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let asked = serve(&bluez, None, Duration::from_millis(80)).await;
    let result = bluez.run(&pair(NEW)).await;
    assert_eq!(result, Err("Authentication Rejected".to_owned()));
    {
        let asked = asked.lock().unwrap();
        assert!(matches!(asked.first(), Some(Ask::Confirm { .. })));
        assert!(matches!(asked.last(), Some(Ask::Cancel)));
    }
    assert!(!gadget(&fake).await.paired);
}

#[tokio::test]
async fn each_pairing_registers_the_agent_and_has_it_forgotten_after() {
    let fake = Fake::pairing(None, Scenario::Confirm(1)).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    serve(&bluez, Some(Answer::Yes), WAIT).await;
    assert_eq!(bluez.run(&pair(NEW)).await, Ok(()));
    assert_eq!(bluez.run(&pair(NEW)).await, Ok(()));
    let count = |what: &str| fake.log().iter().filter(|l| l.starts_with(what)).count();
    assert_eq!((count("RegisterAgent"), count("UnregisterAgent")), (2, 2));
}

#[tokio::test]
async fn without_an_agent_on_our_side_bluez_gets_no_answer_and_the_pairing_is_given_up() {
    let fake = Fake::pairing(None, Scenario::Confirm(1)).await;
    // A connection with no object server, which says nothing to a call: one of `connect` has
    // one, as that of the panel does, and would tell BlueZ that there is no such object.
    let silent = fake.bus.builder().build().await.unwrap();
    let bluez = Bluez::new(silent);
    let result = bluez.pair_within(NEW, Duration::from_millis(300)).await;
    assert_eq!(
        result,
        Err("The pairing took too long and was given up.".to_owned())
    );
    assert!(!gadget(&fake).await.paired);
}

#[tokio::test]
async fn a_pairing_that_takes_too_long_is_canceled_and_says_so() {
    let fake = Fake::pairing(None, Scenario::Confirm(1)).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    serve(&bluez, None, Duration::from_secs(60)).await;
    let result = bluez.pair_within(NEW, Duration::from_millis(150)).await;
    assert_eq!(
        result,
        Err("The pairing took too long and was given up.".to_owned())
    );
    assert!(fake.log().contains(&"CancelPairing".to_owned()));
}

#[tokio::test]
async fn when_bluez_refuses_the_agent_the_pairing_does_not_start_and_says_why() {
    let fake = Fake::refusing_agents("Not permitted").await;
    let bluez = Bluez::new(fake.bus.connect().await);
    serve(&bluez, Some(Answer::Yes), WAIT).await;
    let result = bluez.run(&pair(NEW)).await;
    assert_eq!(result, Err("Not permitted".to_owned()));
    assert!(
        !fake.log().contains(&"Pair".to_owned()),
        "it never got as far as pairing"
    );
}

#[tokio::test]
async fn a_pairing_can_be_canceled() {
    let fake = Fake::start(None).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    let cancel = Command::CancelPairing { device: NEW.into() };
    bluez.run(&cancel).await.unwrap();
    assert_eq!(fake.log(), ["CancelPairing"]);
}

#[tokio::test]
async fn pairing_only_ever_calls_paths_under_bluez() {
    let fake = Fake::start(None).await;
    let bluez = Bluez::new(fake.bus.connect().await);
    for command in [
        pair("/org/freedesktop/systemd1"),
        pair("not a path"),
        Command::CancelPairing {
            device: "/elsewhere".into(),
        },
    ] {
        assert!(bluez.run(&command).await.is_err(), "{command:?}");
    }
    assert!(fake.log().is_empty());
    let _ = ADAPTER;
}
