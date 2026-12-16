use super::*;

fn type_in(confirm: &mut Confirm<u32>, text: &str) {
    for c in text.chars() {
        confirm.handle_key(KeyCode::Char(c));
    }
}

#[test]
fn a_yes_sends_and_anything_else_does_not() {
    let mut yes = Confirm::yes("Stop?".into(), 7_u32);
    assert_eq!(yes.question(), Some("Stop?"));
    assert!(matches!(
        yes.handle_key(KeyCode::Char('y')),
        Answer::Send(7)
    ));
    for key in [
        KeyCode::Char('n'),
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Char('Y'),
    ] {
        let mut yes = Confirm::yes("Stop?".into(), 7_u32);
        assert!(matches!(yes.handle_key(key), Answer::Cancelled), "{key:?}");
    }
}

#[test]
fn a_typed_question_takes_the_name_with_blanks_around_and_nothing_else() {
    let ask = || Confirm::typed("data".into(), 5_u32, "q");
    assert_eq!(ask().question(), None);
    let mut right = ask();
    type_in(&mut right, " data ");
    assert!(matches!(right.handle_key(KeyCode::Enter), Answer::Send(5)));
    let mut wrong = ask();
    type_in(&mut wrong, "Data");
    assert!(matches!(wrong.handle_key(KeyCode::Enter), Answer::Wrong));
    assert!(
        matches!(ask().handle_key(KeyCode::Enter), Answer::Open),
        "an empty line is not sent"
    );
    assert!(matches!(ask().handle_key(KeyCode::Esc), Answer::Cancelled));
    assert!(matches!(ask().handle_key(KeyCode::Char('d')), Answer::Open));
}

#[test]
fn the_question_that_asks_for_a_name_is_drawn_and_a_yes_draws_nothing() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
    let typed = Confirm::typed("x".into(), 1_u32, "Type x to go on");
    terminal.draw(|f| typed.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..12)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(text.contains("Type x to go on") && text.contains("Confirm"));
    let mut blank = Terminal::new(TestBackend::new(100, 12)).unwrap();
    let yes = Confirm::yes("q".into(), 1_u32);
    blank.draw(|f| yes.draw(f, f.area())).unwrap();
    assert!(
        blank
            .backend()
            .buffer()
            .content()
            .iter()
            .all(|c| c.symbol() == " ")
    );
}
