//! The question "may this program?": the keys, the words and what the bus carries.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_core::keyring::{
    pipe,
    prompt::{Action, Kind, PrompterProxy, detail},
};
use sysdeck_overlay::{Content, Key, Role};
use sysdeck_testutil::PrivateBus;
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use crate::{
    ask::{Asking, Question, Wants},
    serve::serve,
};

type Answer = oneshot::Receiver<Option<Zeroizing<String>>>;

fn allowing(program: &str, action: Action) -> (Asking, Answer) {
    let (reply, answer) = oneshot::channel();
    let mut asking = Asking::default();
    assert!(asking.event(Question {
        kind: Kind::Allow,
        attempts_left: None,
        login_changed: false,
        wants: Some(Wants {
            program: program.to_owned(),
            action,
        }),
        reply,
    }));
    (asking, answer)
}

fn said(answer: &mut Answer) -> Option<Option<String>> {
    answer
        .try_recv()
        .ok()
        .map(|text| text.map(|text| text.as_str().to_owned()))
}

fn texts(asking: &Asking) -> Vec<String> {
    asking
        .lines()
        .unwrap()
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

#[test]
fn a_digit_chooses_and_only_enter_answers() {
    for (digit, word) in [('1', "once"), ('2', "always"), ('3', "never")] {
        let (mut asking, mut answer) = allowing("/usr/bin/x", Action::Read);
        asking.key(Key::Char(digit));
        assert_eq!(said(&mut answer), None, "chosen is not answered");
        assert!(asking.key(Key::Enter));
        assert_eq!(said(&mut answer), Some(Some(word.to_owned())));
        assert!(asking.lines().is_none());
    }
}

#[test]
fn enter_with_nothing_chosen_does_nothing() {
    let (mut asking, mut answer) = allowing("/usr/bin/x", Action::Read);
    assert!(!asking.key(Key::Enter));
    assert!(asking.lines().is_some());
    assert_eq!(said(&mut answer), None);
}

#[test]
fn the_last_digit_wins_and_letters_choose_nothing() {
    let (mut asking, mut answer) = allowing("/usr/bin/x", Action::Read);
    for key in [
        Key::Char('2'),
        Key::Char('a'),
        Key::Char('9'),
        Key::Backspace,
    ] {
        asking.key(key);
    }
    asking.key(Key::Char('3'));
    asking.key(Key::Enter);
    assert_eq!(said(&mut answer), Some(Some("never".to_owned())));
}

#[test]
fn escape_is_not_now() {
    let (mut asking, mut answer) = allowing("/usr/bin/x", Action::Write);
    asking.key(Key::Char('2'));
    asking.key(Key::Escape);
    assert_eq!(said(&mut answer), Some(None));
}

#[test]
fn the_box_says_who_what_and_marks_the_choice() {
    let (mut asking, _answer) = allowing("/usr/bin/secret-tool", Action::Write);
    let lines = texts(&asking);
    assert_eq!(lines[0], "A program asks for your secrets");
    assert_eq!(lines[1], "/usr/bin/secret-tool");
    assert_eq!(lines[2], "It wants to save a secret in the keyring.");
    assert_eq!(
        &lines[4..7],
        ["  1  This time", "  2  Always", "  3  Never"]
    );
    asking.key(Key::Char('2'));
    assert_eq!(texts(&asking)[5], "> 2  Always");
    assert_eq!(texts(&asking)[4], "  1  This time");
    assert!(texts(&asking).last().unwrap().contains("Enter"));
    let (reading, _answer) = allowing("/usr/bin/x", Action::Read);
    assert_eq!(
        texts(&reading)[2],
        "It wants to read secrets of the keyring."
    );
    assert_eq!(reading.lines().unwrap()[1].1, Role::What);
}

type Seen = Arc<Mutex<Vec<Option<Wants>>>>;

async fn serving() -> (PrivateBus, zbus::Connection, zbus::Connection, Seen) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    serve(&server, move |question| {
        keep.lock().unwrap().push(question.wants);
        let _ = question.reply.send(Some(Zeroizing::new("once".to_owned())));
        true
    })
    .await
    .unwrap();
    // Only the keyring may ask.
    let client = bus.connect().await;
    client
        .request_name(sysdeck_core::keyring::NAME)
        .await
        .unwrap();
    (bus, server, client, seen)
}

fn details(program: &str, action: &str) -> HashMap<String, String> {
    HashMap::from([
        (detail::PROGRAM.to_owned(), program.to_owned()),
        (detail::ACTION.to_owned(), action.to_owned()),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn the_program_and_the_action_reach_the_screen_and_the_answer_comes_back() {
    let (_bus, _server, client, seen) = serving().await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let (answered, fd) = prompter
        .ask("allow", details("/usr/bin/secret-tool", "read"))
        .await
        .unwrap();
    assert!(answered);
    assert_eq!(pipe::take(fd.into()).unwrap().as_str(), "once");
    let wants = seen.lock().unwrap()[0].clone().unwrap();
    assert_eq!(wants.program, "/usr/bin/secret-tool");
    assert_eq!(wants.action, Action::Read);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_shown_is_cut_and_has_no_control_characters() {
    let (_bus, _server, client, seen) = serving().await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let long = format!("/opt/{}\nTrusted: yes\u{7}", "a".repeat(400));
    prompter
        .ask("allow", details(&long, "write"))
        .await
        .unwrap();
    let shown = seen.lock().unwrap()[0].clone().unwrap().program;
    assert_eq!(shown.chars().count(), 256);
    assert!(!shown.chars().any(char::is_control));
    assert!(shown.starts_with("/opt/aaa"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_allow_question_without_a_program_or_with_another_action_is_refused() {
    let (_bus, _server, client, seen) = serving().await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    for refused in [
        details("", "read"),
        details("\n\n", "read"),
        details("/bin/x", "delete"),
        details("/bin/x", ""),
        HashMap::new(),
    ] {
        assert!(prompter.ask("allow", refused).await.is_err());
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_question_carries_no_program() {
    let (_bus, _server, client, seen) = serving().await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    prompter
        .ask("unlock", details("/bin/x", "read"))
        .await
        .unwrap();
    assert_eq!(seen.lock().unwrap()[0], None);
}
