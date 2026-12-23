use super::*;

// --- first visit ---

#[test]
fn starting_runs_every_panels_start_and_opens_the_first_one() {
    let (mut app, [la, lb, lc]) = three();
    assert_eq!(app.start().len(), 4);
    assert_eq!(
        [
            la.borrow().started,
            lb.borrow().started,
            lc.borrow().started
        ],
        [1, 1, 1]
    );
    assert_eq!(
        [la.borrow().opened, lb.borrow().opened, lc.borrow().opened],
        [1, 0, 0]
    );
}

#[test]
fn a_panel_is_opened_on_its_first_visit_only() {
    let (mut app, [la, lb, _]) = three();
    app.start();
    assert_eq!(app.handle_key(KeyCode::Down).len(), 1, "first visit to b");
    assert_eq!(lb.borrow().opened, 1);
    assert!(
        app.handle_key(KeyCode::Up).is_empty(),
        "a was opened at start"
    );
    assert!(
        app.handle_key(KeyCode::Down).is_empty(),
        "second visit to b"
    );
    assert_eq!((la.borrow().opened, lb.borrow().opened), (1, 1));
}

#[test]
fn going_up_also_opens_a_panel_for_the_first_time() {
    let (mut app, [_, _, lc]) = three();
    assert_eq!(app.handle_key(KeyCode::Up).len(), 1);
    assert_eq!(lc.borrow().opened, 1);
}

// --- messages ---

#[test]
fn a_message_reaches_the_panel_it_is_addressed_to() {
    let (mut app, [la, lb, _]) = three();
    app.apply(Update {
        panel: "b",
        message: Box::new(5_u32),
    });
    assert_eq!(lb.borrow().messages, [5]);
    assert!(la.borrow().messages.is_empty());
}

#[test]
fn a_message_for_a_panel_that_is_not_there_is_dropped() {
    let (mut app, logs) = three();
    app.apply(Update {
        panel: "gone",
        message: Box::new(1_u32),
    });
    assert!(logs.iter().all(|l| l.borrow().messages.is_empty()));
}

// --- no panels ---

#[test]
fn an_app_without_panels_does_nothing_and_does_not_crash() {
    let mut app = App::with_panels(vec![]);
    assert!(app.start().is_empty());
    app.next();
    app.prev();
    assert!(app.handle_key(KeyCode::Down).is_empty());
    assert!(app.handle_key(KeyCode::Enter).is_empty());
    assert_eq!(app.focus(), Focus::Sidebar, "there is no work area to open");
    assert!(app.handle_key(KeyCode::Char('r')).is_empty());
    app.apply(Update {
        panel: "a",
        message: Box::new(1_u32),
    });
    assert!(app.selected_panel_mut().is_none());
    app.handle_key(KeyCode::Char('q'));
    assert!(app.should_quit);
}
