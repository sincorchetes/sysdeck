//! The callback on its happy path: what is asked, what is answered and what is handed over.

use super::{
    support::{answer, call, scripted},
    *,
};
use crate::testing::freed;

#[test]
fn a_question_is_answered_and_the_answer_is_handed_over_as_a_c_string() {
    let (mut handler, log) = scripted(vec![answer(b"hunter2")]);

    let outcome = call(&mut handler, &[(1, b"Password: ")]);

    assert_eq!(outcome.code, PAM_SUCCESS);
    assert_eq!(outcome.answers, [Some(b"hunter2".to_vec())]);
    assert_eq!(*log.borrow(), [(Style::Hidden, b"Password: ".to_vec())]);
    assert_eq!(freed(), 0, "what PAM owns is not freed here");
}

#[test]
fn each_style_reaches_the_conversation_as_its_own_and_in_order() {
    let replies = vec![
        answer(b"ana"),
        Reply::Nothing,
        answer(b"123456"),
        Reply::Nothing,
    ];
    let (mut handler, log) = scripted(replies);

    let outcome = call(
        &mut handler,
        &[
            (2, b"login: "),
            (4, b"Welcome"),
            (1, b"Code: "),
            (3, b"Careful"),
        ],
    );

    assert_eq!(outcome.code, PAM_SUCCESS);
    assert_eq!(
        outcome.answers,
        [Some(b"ana".to_vec()), None, Some(b"123456".to_vec()), None]
    );
    let styles: Vec<Style> = log.borrow().iter().map(|(style, _)| *style).collect();
    assert_eq!(
        styles,
        [Style::Visible, Style::Info, Style::Hidden, Style::Error]
    );
}

#[test]
fn text_that_is_not_utf8_reaches_the_conversation_whole() {
    let (mut handler, log) = scripted(vec![Reply::Nothing]);

    call(&mut handler, &[(4, &[0xFF, 0xFE, b'x'])]);

    assert_eq!(log.borrow()[0].1, [0xFF, 0xFE, b'x']);
}
