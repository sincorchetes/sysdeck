use ratatui::{Terminal, backend::TestBackend};

use super::{model::Zone, *};

fn zones() -> Zones {
    let zone = |name: &str| Zone {
        name: name.into(),
        interfaces: vec![],
        sources: vec![],
    };
    Zones {
        default: "public".into(),
        zones: vec![zone("home"), zone("public")],
        known_services: vec!["http".into(), "ssh".into()],
    }
}

fn listed(declarative: bool) -> ZonesView {
    let mut view = ZonesView::new(declarative);
    view.apply(Answer::Zones(Ok(zones())));
    view
}

/// A view with the zone `home` open, holding the `ssh` service.
fn opened(declarative: bool) -> ZonesView {
    let mut view = listed(declarative);
    let step = view.handle_key(KeyCode::Enter);
    assert_eq!(step, Step::Ask(Request::Contents("home".into())));
    let entries = vec![Entry::Service("ssh".into())];
    view.apply(Answer::Contents("home".into(), Ok(entries)));
    view
}

fn type_in(view: &mut ZonesView, text: &str) {
    for c in text.chars() {
        assert_eq!(view.handle_key(KeyCode::Char(c)), Step::Stay);
    }
    view.handle_key(KeyCode::Enter);
}

fn entries(view: &ZonesView) -> Vec<String> {
    match &view.open.as_ref().unwrap().entries {
        Load::Ready(e) => e.iter().map(ToString::to_string).collect(),
        _ => panic!("not loaded"),
    }
}

fn screen(view: &ZonesView) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
    terminal.draw(|f| view.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn a_port_is_added_only_after_a_yes() {
    let mut view = opened(false);
    view.handle_key(KeyCode::Char('p'));
    type_in(&mut view, "8080/tcp");
    assert!(screen(&view).contains("8080/tcp"));
    let step = view.handle_key(KeyCode::Char('y'));
    let change = Change::Add {
        zone: "home".into(),
        entry: Entry::Port(Port::parse("8080/tcp").unwrap()),
    };
    assert_eq!(step, Step::Ask(Request::Apply(change.clone())));
    view.apply(Answer::Applied(change, Ok(())));
    assert_eq!(entries(&view), ["ssh", "8080/tcp"]);
    assert!(!view.busy);
}

#[test]
fn any_other_key_cancels_and_nothing_is_asked() {
    let mut view = opened(false);
    view.handle_key(KeyCode::Char('x'));
    assert_eq!(view.handle_key(KeyCode::Char('n')), Step::Stay);
    assert!(view.modal.is_none() && !view.busy);
}

#[test]
fn removing_ssh_warns_and_a_failure_leaves_the_list_as_it_was() {
    let mut view = opened(false);
    view.handle_key(KeyCode::Char('x'));
    let Some(Modal::Confirm(change)) = &view.modal else {
        panic!("no question");
    };
    let change = change.clone();
    assert_eq!(
        draw::question(&change).len(),
        2,
        "the question and the warning"
    );
    view.handle_key(KeyCode::Char('y'));
    view.apply(Answer::Applied(change.clone(), Err(Failure::Denied)));
    assert_eq!(entries(&view), ["ssh"]);
    view.apply(Answer::Applied(change, Ok(())));
    assert!(entries(&view).is_empty());
}

#[test]
fn a_bad_port_or_an_unknown_service_keeps_the_box_open() {
    for (key, text) in [('p', "80"), ('s', "nope")] {
        let mut view = opened(false);
        view.handle_key(KeyCode::Char(key));
        type_in(&mut view, text);
        assert!(view.note.is_some());
        assert!(matches!(
            view.modal,
            Some(Modal::AddService(_) | Modal::AddPort(_))
        ));
    }
    let mut view = opened(false);
    view.handle_key(KeyCode::Char('s'));
    type_in(&mut view, "http");
    assert!(matches!(view.modal, Some(Modal::Confirm(_))));
}

#[test]
fn a_declarative_system_is_only_looked_at() {
    let mut view = opened(true);
    for key in ['s', 'p', 'x'] {
        view.handle_key(KeyCode::Char(key));
        assert!(view.modal.is_none());
        assert!(view.note.is_some());
    }
    let mut view = listed(true);
    view.handle_key(KeyCode::Char('D'));
    assert!(view.modal.is_none());
}

#[test]
fn the_default_zone_changes_after_a_yes() {
    let mut view = listed(false);
    view.handle_key(KeyCode::Char('D'));
    let change = Change::SetDefault {
        zone: "home".into(),
    };
    assert_eq!(
        view.handle_key(KeyCode::Char('y')),
        Step::Ask(Request::Apply(change.clone()))
    );
    view.apply(Answer::Applied(change, Ok(())));
    assert!(matches!(&view.zones, Load::Ready(z) if z.default == "home"));
}

#[test]
fn escape_goes_back_a_level_and_then_closes() {
    let mut view = opened(false);
    assert_eq!(view.handle_key(KeyCode::Esc), Step::Stay);
    assert!(view.open.is_none());
    assert_eq!(view.handle_key(KeyCode::Esc), Step::Close);
}

#[test]
fn an_answer_for_another_zone_is_dropped_and_the_cursor_stays_inside() {
    let mut view = opened(false);
    view.apply(Answer::Contents("public".into(), Ok(vec![])));
    assert_eq!(entries(&view), ["ssh"]);
    view.handle_key(KeyCode::Char('j'));
    assert_eq!(view.open.as_ref().unwrap().cursor, 0);
}

#[test]
fn what_failed_is_drawn_and_r_reads_again() {
    let mut view = ZonesView::new(false);
    view.apply(Answer::Zones(Err(Failure::Unavailable)));
    assert!(screen(&view).contains("firewalld"));
    assert_eq!(
        view.handle_key(KeyCode::Char('r')),
        Step::Ask(Request::Zones)
    );
}
