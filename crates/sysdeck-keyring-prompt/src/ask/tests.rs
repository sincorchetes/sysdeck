use super::*;

fn ask(kind: Kind, left: Option<u32>) -> (Asking, oneshot::Receiver<Option<Zeroizing<String>>>) {
    let (reply, answer) = oneshot::channel();
    let mut asking = Asking::default();
    assert!(asking.event(Question {
        kind,
        attempts_left: left,
        login_changed: false,
        wants: None,
        reply,
    }));
    (asking, answer)
}

fn type_in(asking: &mut Asking, text: &str) {
    for c in text.chars() {
        asking.key(Key::Char(c));
    }
}

fn answer(mut receiver: oneshot::Receiver<Option<Zeroizing<String>>>) -> Option<Option<String>> {
    receiver
        .try_recv()
        .ok()
        .map(|answer| answer.map(|text| text.as_str().to_owned()))
}

#[test]
fn nothing_is_shown_until_something_is_asked() {
    let asking = Asking::default();
    assert!(asking.lines().is_none());
    let mut asking = asking;
    assert!(!asking.key(Key::Char('a')) && !asking.key(Key::Enter));
}

#[test]
fn a_password_is_typed_and_sent_with_enter() {
    let (mut asking, receiver) = ask(Kind::Unlock, None);
    assert!(asking.lines().is_some());
    type_in(&mut asking, "correct horse");
    asking.key(Key::Backspace);
    type_in(&mut asking, "e");
    assert!(asking.key(Key::Enter));
    assert_eq!(answer(receiver), Some(Some("correct horse".to_owned())));
    assert!(asking.lines().is_none(), "the box goes");
}

#[test]
fn enter_with_nothing_typed_sends_nothing() {
    let (mut asking, receiver) = ask(Kind::Unlock, None);
    assert!(!asking.key(Key::Enter));
    assert_eq!(answer(receiver), None);
    assert!(asking.lines().is_some());
}

#[test]
fn escape_closes_the_question() {
    let (mut asking, receiver) = ask(Kind::Unlock, None);
    type_in(&mut asking, "half");
    asking.key(Key::Escape);
    assert_eq!(answer(receiver), Some(None));
    assert!(asking.lines().is_none());
}

#[test]
fn a_new_password_is_asked_twice_and_sent_when_they_are_the_same() {
    let (mut asking, receiver) = ask(Kind::Create, None);
    type_in(&mut asking, "correct horse");
    asking.key(Key::Enter);
    assert_eq!(asking.active.as_ref().unwrap().stage, Stage::Again);
    assert!(asking.active.as_ref().unwrap().typed.is_empty());
    type_in(&mut asking, "correct horse");
    asking.key(Key::Enter);
    assert_eq!(answer(receiver), Some(Some("correct horse".to_owned())));
}

#[test]
fn two_passwords_that_differ_start_again_and_say_so() {
    let (mut asking, receiver) = ask(Kind::Create, None);
    type_in(&mut asking, "correct horse");
    asking.key(Key::Enter);
    type_in(&mut asking, "correct hors");
    asking.key(Key::Enter);
    let active = asking.active.as_ref().unwrap();
    assert!(active.mismatch);
    assert_eq!(active.stage, Stage::First);
    assert!(active.typed.is_empty());
    assert_eq!(answer(receiver), None);
    type_in(&mut asking, "again");
    asking.key(Key::Enter);
    assert!(!asking.active.as_ref().unwrap().mismatch);
}

#[test]
fn a_password_is_cut_at_the_most_that_is_taken() {
    let (mut asking, _receiver) = ask(Kind::Unlock, None);
    type_in(&mut asking, &"a".repeat(MOST_TYPED + 50));
    assert_eq!(
        asking.active.as_ref().unwrap().typed.chars().count(),
        MOST_TYPED
    );
}

#[test]
fn a_second_question_is_refused_and_the_first_stays() {
    let (mut asking, first) = ask(Kind::Unlock, None);
    let (reply, second) = oneshot::channel();
    assert!(!asking.event(Question {
        kind: Kind::Unlock,
        attempts_left: None,
        login_changed: false,
        wants: None,
        reply,
    }));
    assert_eq!(answer(second), Some(None));
    assert_eq!(answer(first), None);
    assert!(asking.lines().is_some());
}

#[test]
fn what_is_typed_after_the_box_is_gone_does_nothing() {
    let (mut asking, _receiver) = ask(Kind::Unlock, None);
    asking.key(Key::Escape);
    assert!(!asking.key(Key::Char('x')));
}
