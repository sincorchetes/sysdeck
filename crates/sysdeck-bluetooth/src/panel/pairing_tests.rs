//! Pairing from the panel: the key, the questions BlueZ asks and how they are answered.

use tokio::sync::oneshot;

use super::tests::{device, press, sent, snapshot};
use super::*;
use crate::{
    agent::{Answer, Ask, Request},
    prompt::Kind,
};

const PATH: &str = "/org/bluez/hci0/dev_Gadget";

/// A panel (not yet shown, so its commands can be read) with a device that is not paired.
fn with_a_stranger() -> BluetoothPanel {
    let mut stranger = device("Gadget", false, false);
    stranger.paired = false;
    let mut panel = BluetoothPanel::new();
    panel.status = Load::Ready(snapshot(true, false, vec![stranger]));
    panel
}

fn question(ask: Ask) -> (Message, oneshot::Receiver<Answer>) {
    let (reply, answer) = oneshot::channel();
    let request = Request {
        ask,
        reply: Some(reply),
    };
    (Message::Ask(request), answer)
}

fn shown(ask: Ask) -> Message {
    Message::Ask(Request { ask, reply: None })
}

fn deliver(panel: &mut BluetoothPanel, message: Message) {
    panel.apply(Box::new(message));
}

fn confirm_ask() -> Ask {
    Ask::Confirm {
        device: PATH.into(),
        passkey: 123_456,
    }
}

fn pair_command() -> Command {
    Command::Pair {
        device: PATH.into(),
    }
}

/// A panel in the middle of a pairing, with BlueZ asking to confirm a number.
fn pairing() -> (BluetoothPanel, oneshot::Receiver<Answer>) {
    let mut panel = with_a_stranger();
    press(&mut panel, KeyCode::Char('P'));
    let (message, answer) = question(confirm_ask());
    deliver(&mut panel, message);
    (panel, answer)
}

#[test]
fn p_capital_pairs_with_a_device_that_is_not_paired() {
    let mut panel = with_a_stranger();
    press(&mut panel, KeyCode::Char('P'));
    assert_eq!(sent(&mut panel), [pair_command()]);
    assert_eq!(panel.pending, 1);
}

#[test]
fn a_device_that_is_paired_says_so_and_sends_nothing() {
    let mut panel = BluetoothPanel::new();
    panel.status = Load::Ready(snapshot(true, false, vec![device("Speaker", true, false)]));
    press(&mut panel, KeyCode::Char('P'));
    assert!(sent(&mut panel).is_empty());
    assert_eq!(panel.notice.as_deref(), Some("Speaker is already paired."));
}

#[test]
fn only_one_pairing_goes_on_at_a_time() {
    let mut panel = with_a_stranger();
    press(&mut panel, KeyCode::Char('P'));
    press(&mut panel, KeyCode::Char('P'));
    assert_eq!(sent(&mut panel), [pair_command()]);
    assert_eq!(
        panel.notice.as_deref(),
        Some("A pairing is already going on.")
    );
}

#[test]
fn a_pairing_that_cannot_be_queued_is_not_taken_as_started() {
    let mut panel = with_a_stranger();
    for _ in 0..QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('p'));
    }
    press(&mut panel, KeyCode::Char('P'));
    assert!(panel.pairing.is_none());
    assert!(panel.notice.is_some());
}

#[test]
fn a_question_from_bluez_takes_over_the_keyboard_and_names_the_device() {
    let (panel, _answer) = pairing();
    assert!(panel.captures_text());
    let prompt = panel.prompt.as_ref().unwrap();
    assert_eq!(prompt.device, "Gadget");
    assert_eq!(prompt.kind, Kind::Confirm(123_456));
}

#[test]
fn a_yes_goes_to_bluez_and_closes_the_question() {
    let (mut panel, mut answer) = pairing();
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(answer.try_recv().unwrap(), Answer::Yes);
    assert!(panel.prompt.is_none() && !panel.captures_text());
}

#[test]
fn a_no_or_an_escape_refuses() {
    for key in [KeyCode::Char('n'), KeyCode::Esc] {
        let (mut panel, mut answer) = pairing();
        press(&mut panel, key);
        assert_eq!(answer.try_recv().unwrap(), Answer::No, "{key:?}");
        assert!(panel.prompt.is_none());
    }
}

#[test]
fn while_a_question_is_open_the_other_keys_do_not_act_on_the_list() {
    let (mut panel, _answer) = pairing();
    for key in ['j', 'p', 'x', 't', 's', 'c'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert_eq!(
        sent(&mut panel),
        [pair_command()],
        "only the pairing was sent"
    );
    assert!(panel.prompt.is_some());
}

#[test]
fn keys_from_the_sidebar_do_not_answer() {
    let (mut panel, mut answer) = pairing();
    panel.handle_key(KeyCode::Char('y'), Focus::Sidebar);
    assert!(answer.try_recv().is_err());
    assert!(panel.prompt.is_some());
}

#[test]
fn a_pin_is_typed_and_sent() {
    let mut panel = with_a_stranger();
    let (message, mut answer) = question(Ask::Pin {
        device: PATH.into(),
    });
    deliver(&mut panel, message);
    for key in "0000".chars() {
        press(&mut panel, KeyCode::Char(key));
    }
    press(&mut panel, KeyCode::Enter);
    assert_eq!(answer.try_recv().unwrap(), Answer::Pin("0000".into()));
    assert!(panel.prompt.is_none());
}

#[test]
fn a_code_to_type_on_the_device_stays_until_the_pairing_ends_and_is_updated() {
    let mut panel = with_a_stranger();
    for entered in [0, 3] {
        let ask = Ask::ShowPasskey {
            device: PATH.into(),
            passkey: 7,
            entered,
        };
        deliver(&mut panel, shown(ask));
    }
    assert_eq!(
        panel.prompt.as_ref().unwrap().kind,
        Kind::ShowPasskey {
            passkey: 7,
            entered: 3
        }
    );
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.prompt.is_some(), "only Esc leaves it");
}

#[test]
fn escape_on_a_code_for_the_device_cancels_the_pairing() {
    let mut panel = with_a_stranger();
    press(&mut panel, KeyCode::Char('P'));
    let ask = Ask::ShowPin {
        device: PATH.into(),
        pin: "0000".into(),
    };
    deliver(&mut panel, shown(ask));
    press(&mut panel, KeyCode::Esc);
    assert!(panel.prompt.is_none());
    assert_eq!(
        sent(&mut panel),
        [
            pair_command(),
            Command::CancelPairing {
                device: PATH.into()
            }
        ]
    );
}

#[test]
fn escape_with_no_pairing_of_ours_has_nothing_to_cancel() {
    let mut panel = with_a_stranger();
    let ask = Ask::ShowPin {
        device: PATH.into(),
        pin: "0000".into(),
    };
    deliver(&mut panel, shown(ask));
    press(&mut panel, KeyCode::Esc);
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn bluez_taking_a_question_back_closes_it() {
    let (mut panel, _answer) = pairing();
    deliver(&mut panel, shown(Ask::Cancel));
    assert!(panel.prompt.is_none() && !panel.captures_text());
}

#[test]
fn a_second_question_is_refused_while_the_first_waits_for_its_answer() {
    let (mut panel, mut first) = pairing();
    let (message, mut second) = question(Ask::Authorize {
        device: PATH.into(),
    });
    deliver(&mut panel, message);
    assert_eq!(second.try_recv().unwrap(), Answer::No);
    assert_eq!(panel.prompt.as_ref().unwrap().kind, Kind::Confirm(123_456));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(first.try_recv().unwrap(), Answer::Yes);
}

#[test]
fn a_question_takes_the_place_of_a_code_that_was_only_shown() {
    let mut panel = with_a_stranger();
    let ask = Ask::ShowPin {
        device: PATH.into(),
        pin: "0000".into(),
    };
    deliver(&mut panel, shown(ask));
    let (message, _answer) = question(confirm_ask());
    deliver(&mut panel, message);
    assert_eq!(panel.prompt.as_ref().unwrap().kind, Kind::Confirm(123_456));
}

#[test]
fn a_device_that_is_not_on_the_list_is_named_by_its_address() {
    let mut panel = with_a_stranger();
    let ask = Ask::Authorize {
        device: "/org/bluez/hci0/dev_11_22_33_44_55_66".into(),
    };
    deliver(&mut panel, shown(ask));
    assert_eq!(panel.prompt.as_ref().unwrap().device, "11:22:33:44:55:66");
}

#[test]
fn when_the_pairing_ends_its_question_goes_and_a_new_pairing_can_start() {
    let (mut panel, _answer) = pairing();
    deliver(&mut panel, Message::Done(pair_command(), Ok(())));
    assert!(panel.prompt.is_none() && panel.pairing.is_none());
    assert_eq!(panel.pending, 0);
    assert_eq!(panel.notice, None);
    press(&mut panel, KeyCode::Char('P'));
    assert_eq!(sent(&mut panel), [pair_command(), pair_command()]);
}

#[test]
fn a_pairing_that_fails_says_why() {
    let (mut panel, _answer) = pairing();
    let failed = Err("Authentication Failed".to_owned());
    deliver(&mut panel, Message::Done(pair_command(), failed));
    assert_eq!(panel.notice.as_deref(), Some("Authentication Failed"));
    assert!(panel.prompt.is_none() && panel.pairing.is_none());
}

#[test]
fn another_command_ending_does_not_end_the_pairing() {
    let (mut panel, _answer) = pairing();
    let trust = Command::Trust {
        device: PATH.into(),
        on: true,
    };
    deliver(&mut panel, Message::Done(trust, Ok(())));
    assert!(panel.prompt.is_some() && panel.pairing.is_some());
}
