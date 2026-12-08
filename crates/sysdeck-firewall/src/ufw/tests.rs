use ratatui::{Terminal, backend::TestBackend};

use super::*;

fn listed() -> UfwView {
    let mut view = UfwView::default();
    view.apply(Answer::Rules {
        changed: false,
        result: Ok(vec!["allow 22/tcp".into(), "allow 80/tcp".into()]),
    });
    view
}

fn press(view: &mut UfwView, code: KeyCode) -> Step {
    view.handle_key(code)
}

fn screen(view: &UfwView) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn a_rule_is_added_after_the_form_and_a_yes() {
    let mut view = listed();
    press(&mut view, KeyCode::Char('n'));
    press(&mut view, KeyCode::Tab);
    press(&mut view, KeyCode::Tab);
    for c in "443".chars() {
        press(&mut view, KeyCode::Char(c));
    }
    assert_eq!(press(&mut view, KeyCode::Enter), Step::Stay);
    let step = press(&mut view, KeyCode::Char('y'));
    let rule = NewRule::parse("allow", "in", "443", "tcp", "").unwrap();
    assert_eq!(step, Step::Ask(Request::Add(rule)));
    assert!(view.busy && view.modal.is_none());
}

#[test]
fn a_form_without_a_port_is_not_taken() {
    let mut view = listed();
    press(&mut view, KeyCode::Char('n'));
    press(&mut view, KeyCode::Enter);
    assert_eq!(press(&mut view, KeyCode::Char('y')), Step::Stay);
    assert!(matches!(view.modal, Some(Modal::Add(_))));
}

#[test]
fn deleting_and_reloading_ask_first() {
    let mut view = listed();
    press(&mut view, KeyCode::Char('j'));
    press(&mut view, KeyCode::Char('x'));
    assert!(screen(&view).contains("allow 80/tcp"));
    assert_eq!(
        press(&mut view, KeyCode::Char('y')),
        Step::Ask(Request::Delete("allow 80/tcp".into()))
    );
    let mut view = listed();
    press(&mut view, KeyCode::Char('R'));
    assert_eq!(press(&mut view, KeyCode::Char('n')), Step::Stay);
    press(&mut view, KeyCode::Char('R'));
    assert_eq!(
        press(&mut view, KeyCode::Char('y')),
        Step::Ask(Request::Reload)
    );
}

#[test]
fn nothing_else_is_asked_while_a_change_is_going() {
    let mut view = listed();
    view.busy = true;
    for key in ['n', 'x', 'r', 'R'] {
        assert_eq!(press(&mut view, KeyCode::Char(key)), Step::Stay);
        assert!(view.modal.is_none());
    }
}

#[test]
fn a_change_that_fails_keeps_the_list_and_a_reading_that_fails_says_why() {
    let mut view = listed();
    view.apply(Answer::Rules {
        changed: true,
        result: Err(Failure::Denied),
    });
    assert_eq!(view.rules().len(), 2);
    view.apply(Answer::Rules {
        changed: false,
        result: Err(Failure::Unavailable),
    });
    assert!(screen(&view).contains("sysdeck-ufwd"));
    assert_eq!(press(&mut view, KeyCode::Esc), Step::Close);
}
