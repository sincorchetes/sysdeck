//! The passwords NetworkManager asks for while a network is joined.

use sysdeck_core::secrets::Question;

use super::{
    secrets::MOST_WAITING,
    tests::{press, unopened},
    *,
};

type Answer = tokio::sync::oneshot::Receiver<Option<Vec<sysdeck_core::typed::Typed>>>;

fn question(name: &str, fields: &[&str]) -> (Question, Answer) {
    let fields = fields.iter().map(|f| (*f).to_owned()).collect();
    Question::new(name.into(), "vpn".into(), None, fields)
}

fn asked(panel: &mut WifiPanel, name: &str, fields: &[&str]) -> Answer {
    let (question, answer) = question(name, fields);
    panel.apply(Box::new(Message::Ask(question)));
    answer
}

fn type_in(panel: &mut WifiPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

#[test]
fn a_question_opens_the_box_and_takes_over_the_keys() {
    let mut panel = unopened(Snapshot::default());
    let _answer = asked(&mut panel, "work", &["password"]);
    assert!(panel.secret.is_some() && panel.captures_text());
    for key in ['x', 'e', 'c'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert!(
        panel.forgetting.is_none() && panel.editor.is_none(),
        "they were typed, not obeyed"
    );
}

#[test]
fn what_is_typed_goes_back_to_networkmanager_when_sent() {
    let mut panel = unopened(Snapshot::default());
    let mut answer = asked(&mut panel, "work", &["password", "cert-pass"]);
    type_in(&mut panel, "one");
    press(&mut panel, KeyCode::Enter);
    type_in(&mut panel, "two");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.secret.is_none() && !panel.captures_text());
    assert_eq!(
        answer.try_recv().unwrap(),
        Some(vec!["one".into(), "two".into()])
    );
}

#[test]
fn escape_refuses_and_the_next_question_takes_its_place() {
    let mut panel = unopened(Snapshot::default());
    let mut first = asked(&mut panel, "work", &["password"]);
    let mut second = asked(&mut panel, "home", &["password"]);
    assert_eq!(
        panel.secret.as_ref().unwrap().0.connection,
        "work",
        "they wait their turn"
    );
    press(&mut panel, KeyCode::Esc);
    assert_eq!(first.try_recv().unwrap(), None);
    assert_eq!(panel.secret.as_ref().unwrap().0.connection, "home");
    type_in(&mut panel, "x");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(second.try_recv().unwrap(), Some(vec!["x".into()]));
    assert!(panel.secret.is_none());
}

#[test]
fn a_question_networkmanager_gave_up_on_goes_away_and_so_do_the_waiting_ones() {
    let mut panel = unopened(Snapshot::default());
    let (shown, mut shown_answer) = question("work", &["password"]);
    let (waiting, mut waiting_answer) = question("home", &["password"]);
    let (kept, _kept_answer) = question("lab", &["password"]);
    shown.give_up();
    waiting.give_up();
    panel.apply(Box::new(Message::Ask(shown)));
    panel.apply(Box::new(Message::Ask(waiting)));
    panel.apply(Box::new(Message::Ask(kept)));
    panel.next_question();
    assert_eq!(panel.secret.as_ref().unwrap().0.connection, "lab");
    assert!(
        shown_answer.try_recv().is_err() && waiting_answer.try_recv().is_err(),
        "dropped, not answered"
    );
}

#[test]
fn a_question_that_becomes_cancelled_while_it_is_shown_is_taken_off_the_screen() {
    let mut panel = unopened(Snapshot::default());
    let (shown, _answer) = question("work", &["password"]);
    panel.apply(Box::new(Message::Ask(shown)));
    assert!(panel.secret.is_some());
    panel.secret.as_ref().unwrap().0.give_up();
    panel.next_question();
    assert!(panel.secret.is_none() && !panel.captures_text());
}

#[test]
fn more_questions_than_the_panel_will_hold_are_refused() {
    let mut panel = unopened(Snapshot::default());
    let mut answers: Vec<Answer> = (0..MOST_WAITING + 3)
        .map(|i| asked(&mut panel, &format!("vpn{i}"), &["password"]))
        .collect();
    let mut refused = 0;
    for answer in &mut answers {
        refused += usize::from(answer.try_recv().is_ok_and(|v| v.is_none()));
    }
    assert_eq!(
        refused, 2,
        "the shown one and {MOST_WAITING} waiting stay: {refused}"
    );
}

#[test]
fn the_box_is_drawn_over_the_panel() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut panel = unopened(Snapshot::default());
    let _answer = asked(&mut panel, "work", &["password"]);
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..20)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_owned())
        .collect();
    assert!(text.contains("Secrets for work") && text.contains("Password"));
}
