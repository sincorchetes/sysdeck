use sysdeck_panel::Update;
use tokio::sync::mpsc;
use zbus::DBusError;

use super::*;

const DEVICE: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01";
const QUICK: Duration = Duration::from_millis(60);

fn path() -> ObjectPath<'static> {
    ObjectPath::try_from(DEVICE).unwrap()
}

fn agent(wait: Duration) -> (Agent, mpsc::Receiver<Update>) {
    let (tx, rx) = mpsc::channel(8);
    (Agent::waiting(Outbox::new("bluetooth", tx), wait), rx)
}

async fn request(rx: &mut mpsc::Receiver<Update>) -> Request {
    let update = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("a question for the panel in time")
        .expect("something for the panel");
    match *update.message.downcast::<Message>().unwrap() {
        Message::Ask(request) => request,
        other => panic!("expected a question, got {other:?}"),
    }
}

/// The panel's side: takes the next question and answers it. Gives back what was asked.
async fn answer_with(rx: &mut mpsc::Receiver<Update>, answer: Answer) -> Ask {
    let request = request(rx).await;
    request
        .reply
        .expect("a question has a place for the answer")
        .send(answer)
        .unwrap();
    request.ask
}

fn is_rejected<T: std::fmt::Debug>(result: Result<T, Refusal>) -> bool {
    matches!(&result, Err(e) if e.name().as_str() == "org.bluez.Error.Rejected")
}

fn is_canceled<T: std::fmt::Debug>(result: Result<T, Refusal>) -> bool {
    matches!(&result, Err(e) if e.name().as_str() == "org.bluez.Error.Canceled")
}

#[tokio::test]
async fn a_number_is_shown_and_a_yes_confirms_it() {
    let (agent, mut rx) = agent(ANSWER_WITHIN);
    let (result, ask) = tokio::join!(
        agent.request_confirmation(path(), 123_456),
        answer_with(&mut rx, Answer::Yes)
    );
    assert!(result.is_ok());
    assert!(
        matches!(ask, Ask::Confirm { device, passkey } if device == DEVICE && passkey == 123_456)
    );
}

#[tokio::test]
async fn anything_but_a_yes_refuses_the_number() {
    for answer in [Answer::No, Answer::Pin("1234".into()), Answer::Passkey(1)] {
        let (agent, mut rx) = agent(ANSWER_WITHIN);
        let (result, _) = tokio::join!(
            agent.request_confirmation(path(), 1),
            answer_with(&mut rx, answer)
        );
        assert!(is_rejected(result));
    }
}

#[tokio::test]
async fn authorizing_a_device_needs_a_yes_too() {
    let (agent, mut rx) = agent(ANSWER_WITHIN);
    let (yes, ask) = tokio::join!(
        agent.request_authorization(path()),
        answer_with(&mut rx, Answer::Yes)
    );
    assert!(yes.is_ok());
    assert!(matches!(ask, Ask::Authorize { device } if device == DEVICE));
    let (no, _) = tokio::join!(
        agent.request_authorization(path()),
        answer_with(&mut rx, Answer::No)
    );
    assert!(is_rejected(no));
}

#[tokio::test]
async fn a_pin_of_the_right_length_is_given_to_bluez() {
    for pin in ["0", "1234", "1234567890123456"] {
        let (agent, mut rx) = agent(ANSWER_WITHIN);
        let (result, ask) = tokio::join!(
            agent.request_pin_code(path()),
            answer_with(&mut rx, Answer::Pin(pin.into()))
        );
        assert_eq!(result.unwrap(), pin);
        assert!(matches!(ask, Ask::Pin { device } if device == DEVICE));
    }
}

#[tokio::test]
async fn a_pin_that_is_empty_too_long_or_not_a_pin_is_refused() {
    let answers = [
        Answer::Pin(String::new()),
        Answer::Pin("12345678901234567".into()),
        Answer::Yes,
        Answer::Passkey(5),
    ];
    for answer in answers {
        let (agent, mut rx) = agent(ANSWER_WITHIN);
        let (result, _) =
            tokio::join!(agent.request_pin_code(path()), answer_with(&mut rx, answer));
        assert!(is_rejected(result));
    }
}

#[tokio::test]
async fn a_passkey_up_to_six_digits_is_given_to_bluez() {
    for passkey in [0, 42, MAX_PASSKEY] {
        let (agent, mut rx) = agent(ANSWER_WITHIN);
        let (result, ask) = tokio::join!(
            agent.request_passkey(path()),
            answer_with(&mut rx, Answer::Passkey(passkey))
        );
        assert_eq!(result.unwrap(), passkey);
        assert!(matches!(ask, Ask::Passkey { device } if device == DEVICE));
    }
}

#[tokio::test]
async fn a_passkey_beyond_six_digits_or_of_another_kind_is_refused() {
    for answer in [
        Answer::Passkey(MAX_PASSKEY + 1),
        Answer::Passkey(u32::MAX),
        Answer::Pin("123".into()),
        Answer::Yes,
    ] {
        let (agent, mut rx) = agent(ANSWER_WITHIN);
        let (result, _) = tokio::join!(agent.request_passkey(path()), answer_with(&mut rx, answer));
        assert!(is_rejected(result));
    }
}

#[tokio::test]
async fn with_no_answer_in_time_the_pairing_is_refused_and_the_question_taken_down() {
    let (agent, mut rx) = agent(QUICK);
    let result = agent.request_confirmation(path(), 7).await;
    assert!(is_rejected(result));
    assert!(matches!(request(&mut rx).await.ask, Ask::Confirm { .. }));
    let last = request(&mut rx).await;
    assert!(matches!(last.ask, Ask::Cancel) && last.reply.is_none());
}

#[tokio::test]
async fn a_question_the_panel_lets_go_is_a_pairing_canceled() {
    let (agent, mut rx) = agent(ANSWER_WITHIN);
    let drop_it = async { drop(request(&mut rx).await) };
    let (result, ()) = tokio::join!(agent.request_pin_code(path()), drop_it);
    assert!(is_canceled(result));
}

#[tokio::test]
async fn with_the_ui_gone_a_question_is_canceled_at_once() {
    let (agent, rx) = agent(ANSWER_WITHIN);
    drop(rx);
    assert!(is_canceled(agent.request_confirmation(path(), 1).await));
}

#[tokio::test]
async fn codes_to_type_on_the_device_are_shown_without_waiting() {
    let (agent, mut rx) = agent(ANSWER_WITHIN);
    agent.display_passkey(path(), 42, 3).await;
    let shown = request(&mut rx).await;
    assert!(shown.reply.is_none());
    assert!(matches!(
        shown.ask,
        Ask::ShowPasskey { device, passkey: 42, entered: 3 } if device == DEVICE
    ));

    agent.display_pin_code(path(), "12\x1b34".into()).await;
    let Ask::ShowPin { pin, .. } = request(&mut rx).await.ask else {
        panic!("expected a PIN to show");
    };
    assert_eq!(pin, "12?34");
}

#[tokio::test]
async fn bluez_canceling_takes_the_question_down() {
    let (agent, mut rx) = agent(ANSWER_WITHIN);
    agent.cancel().await;
    assert!(matches!(request(&mut rx).await.ask, Ask::Cancel));
}

#[tokio::test]
async fn letting_a_device_use_a_service_is_never_part_of_this() {
    let (agent, _rx) = agent(ANSWER_WITHIN);
    let result = agent.authorize_service(path(), "0000110b-0000-1000-8000-00805f9b34fb".into());
    assert!(is_rejected(result));
}

#[test]
fn the_errors_carry_the_names_bluez_looks_for() {
    assert_eq!(rejected().name().as_str(), "org.bluez.Error.Rejected");
    assert_eq!(canceled().name().as_str(), "org.bluez.Error.Canceled");
}
