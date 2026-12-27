use tokio::sync::oneshot;

use super::*;
use crate::Challenge;

fn challenge() -> Challenge {
    Challenge {
        action_id: "org.example.act".into(),
        message: "Authentication is needed".into(),
        user: "alice".into(),
    }
}

/// A prompt with a request on screen and a question waiting, and the answer's receiver.
fn asking(echo: bool) -> (Prompt, oneshot::Receiver<Option<Typed>>) {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge()));
    let (reply, answer) = oneshot::channel();
    prompt.apply(Ask::Prompt {
        text: "Secret word: ".into(),
        echo,
        reply,
    });
    (prompt, answer)
}

fn type_text(prompt: &mut Prompt, text: &str) {
    for c in text.chars() {
        assert!(prompt.handle_key(Key::Char(c)));
    }
}

#[test]
fn nothing_is_on_screen_until_a_request_begins() {
    let mut prompt = Prompt::default();
    assert!(!prompt.is_active());
    assert!(!prompt.handle_key(Key::Char('q')), "the keys are not ours");
}

#[test]
fn a_request_shows_what_polkit_asked_before_any_question() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge()));
    let request = prompt.request().unwrap();
    assert_eq!(request.challenge, challenge());
    assert!(request.question.is_none());
    assert!(prompt.is_active());
}

#[test]
fn typed_text_is_answered_with_enter() {
    let (mut prompt, mut answer) = asking(false);
    type_text(&mut prompt, "hunter2");
    prompt.handle_key(Key::Enter);
    assert_eq!(answer.try_recv().unwrap(), Some(Typed::of("hunter2")));
    let request = prompt.request().unwrap();
    assert!(request.question.is_none(), "the question is answered");
    assert!(request.typed.is_empty(), "and the text is gone");
}

#[test]
fn backspace_removes_the_last_character() {
    let (mut prompt, mut answer) = asking(false);
    type_text(&mut prompt, "abc");
    prompt.handle_key(Key::Backspace);
    prompt.handle_key(Key::Enter);
    assert_eq!(answer.try_recv().unwrap(), Some(Typed::of("ab")));
}

#[test]
fn backspace_on_nothing_typed_is_harmless() {
    let (mut prompt, _answer) = asking(false);
    assert!(prompt.handle_key(Key::Backspace));
    assert!(prompt.request().unwrap().typed.is_empty());
}

#[test]
fn escape_gives_up_the_question() {
    let (mut prompt, mut answer) = asking(false);
    type_text(&mut prompt, "half");
    prompt.handle_key(Key::Escape);
    assert_eq!(answer.try_recv().unwrap(), None);
    assert!(prompt.request().unwrap().typed.is_empty());
    assert!(
        prompt.is_active(),
        "the agent ends the request, not the prompt"
    );
}

#[test]
fn escape_with_no_question_hides_the_prompt() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge()));
    assert!(prompt.handle_key(Key::Escape));
    assert!(!prompt.is_active());
}

#[test]
fn characters_are_not_collected_when_nothing_is_asked() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge()));
    type_text(&mut prompt, "abc");
    assert!(prompt.request().unwrap().typed.is_empty());
}

#[test]
fn enter_with_no_question_does_nothing() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge()));
    assert!(prompt.handle_key(Key::Enter));
    assert!(prompt.is_active());
}

#[test]
fn every_key_is_taken_while_a_request_is_on_screen() {
    let (mut prompt, _answer) = asking(false);
    for code in [Key::Other, Key::Char('x')] {
        assert!(prompt.handle_key(code), "{code:?}");
    }
}

#[test]
fn a_wrong_answer_shows_the_attempts_left_and_forgets_old_messages() {
    let (mut prompt, _answer) = asking(false);
    prompt.apply(Ask::Notice {
        text: "old".into(),
        error: false,
    });
    prompt.apply(Ask::Failed { attempts_left: 2 });
    let request = prompt.request().unwrap();
    assert_eq!(request.attempts_left, Some(2));
    assert!(request.notices.is_empty());
}

#[test]
fn a_new_question_starts_with_an_empty_text() {
    let (mut prompt, _answer) = asking(false);
    type_text(&mut prompt, "left over");
    let (reply, _next) = oneshot::channel();
    prompt.apply(Ask::Prompt {
        text: "again: ".into(),
        echo: true,
        reply,
    });
    let request = prompt.request().unwrap();
    assert!(request.typed.is_empty());
    let question = request.question.as_ref().unwrap();
    assert_eq!((question.text.as_str(), question.echo), ("again: ", true));
}

#[test]
fn only_the_last_messages_are_kept() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(challenge()));
    for n in 1..=5 {
        prompt.apply(Ask::Notice {
            text: format!("m{n}"),
            error: n == 5,
        });
    }
    let notices = &prompt.request().unwrap().notices;
    assert_eq!(
        notices,
        &[
            Notice {
                text: "m3".into(),
                error: false
            },
            Notice {
                text: "m4".into(),
                error: false
            },
            Notice {
                text: "m5".into(),
                error: true
            },
        ]
    );
}

#[test]
fn the_end_of_the_request_removes_the_prompt() {
    let (mut prompt, _answer) = asking(false);
    prompt.apply(Ask::End);
    assert!(!prompt.is_active());
}

#[test]
fn a_question_with_no_request_on_screen_is_answered_with_giving_up() {
    let mut prompt = Prompt::default();
    let (reply, mut answer) = oneshot::channel();
    prompt.apply(Ask::Prompt {
        text: "x".into(),
        echo: false,
        reply,
    });
    assert_eq!(answer.try_recv().unwrap(), None);
}

#[test]
fn messages_and_failures_with_no_request_are_ignored() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Notice {
        text: "x".into(),
        error: true,
    });
    prompt.apply(Ask::Failed { attempts_left: 1 });
    assert!(!prompt.is_active());
}

#[test]
fn a_new_request_replaces_an_old_one_and_its_question_gives_up() {
    let (mut prompt, mut answer) = asking(false);
    prompt.apply(Ask::Begin(Challenge {
        user: "bob".into(),
        ..challenge()
    }));
    assert_eq!(prompt.request().unwrap().challenge.user, "bob");
    assert!(answer.try_recv().is_err(), "the question was dropped");
}

#[test]
fn what_was_typed_is_in_no_debug_of_the_prompt_and_the_rest_is() {
    let (mut prompt, _answer) = asking(false);
    type_text(&mut prompt, "hunter2-swordfish");
    let shown = format!("{prompt:?}");
    assert!(!shown.contains("hunter2"), "{shown}");
    assert!(!shown.contains("swordfish"), "{shown}");
    assert!(shown.contains("[hidden]"), "{shown}");
    assert!(shown.contains("org.example.act"), "{shown}");
    assert!(shown.contains("Secret word"), "{shown}");
}

#[test]
fn what_is_typed_is_one_line_and_no_longer_than_a_secret_may_be() {
    let (mut prompt, mut answer) = asking(false);
    type_text(&mut prompt, "ab");
    // A control character is a key of the prompt that is not for the answer.
    assert!(prompt.handle_key(Key::Char('\n')));
    for _ in 0..sysdeck_core::typed::MOST {
        prompt.handle_key(Key::Char('x'));
    }
    prompt.handle_key(Key::Enter);
    let sent = answer.try_recv().unwrap().unwrap();
    assert_eq!(sent.expose().len(), sysdeck_core::typed::MOST);
    assert!(sent.expose().starts_with("abx"));
    assert!(!sent.expose().contains('\n'));
}
