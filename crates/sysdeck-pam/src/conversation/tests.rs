use super::*;

/// Answers each message in turn with what it was given, and keeps what it was asked.
struct Scripted {
    replies: Vec<Reply>,
    seen: Vec<(Style, Vec<u8>)>,
}

impl Conversation for Scripted {
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply {
        self.seen.push((style, text.to_vec()));
        if self.replies.is_empty() {
            Reply::Cancel
        } else {
            self.replies.remove(0)
        }
    }
}

#[test]
fn only_questions_wait_for_an_answer() {
    assert!(Style::Visible.asks());
    assert!(Style::Hidden.asks());
    assert!(!Style::Info.asks());
    assert!(!Style::Error.asks());
}

#[test]
fn a_conversation_can_be_held_as_an_object_and_gets_the_text_as_bytes() {
    let answer = Secret::from_bytes(b"hunter2").unwrap();
    let mut conversation: Box<dyn Conversation> = Box::new(Scripted {
        replies: vec![Reply::Answer(answer), Reply::Nothing],
        seen: vec![],
    });

    let first = conversation.ask(Style::Hidden, b"Password: ");
    // PAM's text may not be UTF-8, and it still gets through.
    let second = conversation.ask(Style::Info, &[0xFF, 0xFE]);
    let third = conversation.ask(Style::Visible, b"Code: ");

    assert!(matches!(first, Reply::Answer(secret) if secret.as_bytes() == b"hunter2"));
    assert!(matches!(second, Reply::Nothing));
    assert!(matches!(third, Reply::Cancel), "an empty script cancels");
}

#[test]
fn an_answer_is_not_shown_when_a_reply_is_printed() {
    let reply = Reply::Answer(Secret::from_bytes(b"hunter2").unwrap());
    assert_eq!(format!("{reply:?}"), "Answer(Secret(..))");
}
