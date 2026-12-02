use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, Update};

use super::*;
use crate::fake::{SharedLog, fake};

/// An app with three fake panels `a`, `b` and `c`, and their logs.
fn three() -> (App, [SharedLog; 3]) {
    let ((a, la), (b, lb), (c, lc)) = (fake("a"), fake("b"), fake("c"));
    (App::with_panels(vec![a, b, c]), [la, lb, lc])
}

fn selected_id(app: &App) -> &'static str {
    app.panels()[app.selected()].id()
}

fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.handle_key(*code);
    }
}

// --- navigation ---

#[test]
fn starts_on_the_first_panel_with_the_sidebar_focused() {
    let (app, _) = three();
    assert_eq!(selected_id(&app), "a");
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit);
}

#[test]
fn next_advances_and_wraps() {
    let (mut app, _) = three();
    app.next();
    assert_eq!(selected_id(&app), "b");
    app.next();
    app.next();
    assert_eq!(selected_id(&app), "a");
}

#[test]
fn prev_wraps_to_the_last() {
    let (mut app, _) = three();
    app.prev();
    assert_eq!(selected_id(&app), "c");
    app.prev();
    assert_eq!(selected_id(&app), "b");
}

#[test]
fn down_keys_select_the_next_panel() {
    for code in [KeyCode::Down, KeyCode::Char('j')] {
        let (mut app, _) = three();
        app.handle_key(code);
        assert_eq!(selected_id(&app), "b", "{code:?}");
    }
}

#[test]
fn up_keys_select_the_previous_panel() {
    for code in [KeyCode::Up, KeyCode::Char('k')] {
        let (mut app, _) = three();
        app.handle_key(code);
        assert_eq!(selected_id(&app), "c", "{code:?}");
    }
}

#[test]
fn q_quits_from_anywhere_and_esc_quits_from_the_sidebar() {
    for (focus_keys, quit_key) in [
        (vec![], KeyCode::Char('q')),
        (vec![], KeyCode::Esc),
        (vec![KeyCode::Enter], KeyCode::Char('q')),
    ] {
        let (mut app, _) = three();
        press(&mut app, &focus_keys);
        app.handle_key(quit_key);
        assert!(app.should_quit, "{quit_key:?} after {focus_keys:?}");
    }
}

#[test]
fn quit_sets_the_flag() {
    let (mut app, _) = three();
    app.quit();
    assert!(app.should_quit);
}

// --- focus ---

#[test]
fn open_keys_move_the_focus_to_the_work_area() {
    for code in [KeyCode::Enter, KeyCode::Right, KeyCode::Char('l')] {
        let (mut app, _) = three();
        app.handle_key(code);
        assert_eq!(app.focus(), Focus::Work, "{code:?}");
    }
}

#[test]
fn back_keys_return_to_the_sidebar_and_esc_does_not_quit_from_the_work_area() {
    for code in [KeyCode::Esc, KeyCode::Left, KeyCode::Char('h')] {
        let (mut app, _) = three();
        app.handle_key(KeyCode::Enter);
        app.handle_key(code);
        assert_eq!(app.focus(), Focus::Sidebar, "{code:?}");
        assert!(!app.should_quit, "{code:?}");
    }
}

#[test]
fn the_shell_keys_are_not_passed_to_the_panel() {
    let (mut app, [la, ..]) = three();
    press(
        &mut app,
        &[KeyCode::Down, KeyCode::Up, KeyCode::Enter, KeyCode::Esc],
    );
    assert!(la.borrow().keys.is_empty(), "{:?}", la.borrow().keys);
}

// --- keys for the panel ---

#[test]
fn other_keys_go_to_the_selected_panel_with_the_current_focus() {
    let (mut app, [la, lb, lc]) = three();
    app.handle_key(KeyCode::Down); // b
    assert_eq!(app.handle_key(KeyCode::Char('r')).len(), 1);
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::Tab);

    assert_eq!(
        lb.borrow().keys,
        [
            (KeyCode::Char('r'), Focus::Sidebar),
            (KeyCode::Tab, Focus::Work)
        ]
    );
    assert!(la.borrow().keys.is_empty() && lc.borrow().keys.is_empty());
}

#[test]
fn in_the_work_area_the_arrows_scroll_instead_of_changing_panel() {
    let (mut app, [_, lb, _]) = three();
    app.handle_key(KeyCode::Down); // b
    app.handle_key(KeyCode::Enter);
    press(&mut app, &[KeyCode::Down, KeyCode::Char('j'), KeyCode::Up]);
    assert_eq!(selected_id(&app), "b");
    assert_eq!(lb.borrow().keys.len(), 3);
}

#[test]
fn a_panel_taking_text_gets_every_key_while_it_has_the_focus() {
    let (mut app, [la, _, _]) = three();
    app.handle_key(KeyCode::Enter);
    la.borrow_mut().capturing = true;
    press(
        &mut app,
        &[KeyCode::Char('q'), KeyCode::Char('h'), KeyCode::Esc],
    );
    assert!(!app.should_quit);
    assert_eq!(app.focus(), Focus::Work);
    assert_eq!(
        la.borrow().keys,
        [
            (KeyCode::Char('q'), Focus::Work),
            (KeyCode::Char('h'), Focus::Work),
            (KeyCode::Esc, Focus::Work)
        ]
    );
}

#[test]
fn once_the_panel_stops_taking_text_the_shell_keys_work_again() {
    let (mut app, [la, _, _]) = three();
    app.handle_key(KeyCode::Enter);
    la.borrow_mut().capturing = true;
    app.handle_key(KeyCode::Char('x'));
    la.borrow_mut().capturing = false;
    app.handle_key(KeyCode::Char('h'));
    assert_eq!(app.focus(), Focus::Sidebar);
    assert_eq!(la.borrow().keys.len(), 1);
}

#[test]
fn from_the_sidebar_a_panel_taking_text_does_not_get_the_shell_keys() {
    let (mut app, [la, _, _]) = three();
    la.borrow_mut().capturing = true;
    app.handle_key(KeyCode::Char('q'));
    assert!(app.should_quit);
    assert!(la.borrow().keys.is_empty());
}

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

#[test]
fn the_default_app_has_the_registry_panels() {
    assert_eq!(App::new().panels().len(), crate::registry::panels().len());
}

#[test]
fn b_folds_and_unfolds_the_module_list_only_while_it_has_the_focus() {
    let mut app = App::with_panels(vec![fake("a").0, fake("b").0]);
    assert!(!app.is_folded());
    app.handle_key(KeyCode::Char('b'));
    assert!(app.is_folded());
    app.handle_key(KeyCode::Char('b'));
    assert!(!app.is_folded());
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::Char('b'));
    assert!(!app.is_folded(), "in the work area the key is the panel's");
}

#[test]
fn the_fold_key_is_in_the_help() {
    let keys: Vec<String> = crate::help::shell_group()
        .shortcuts
        .iter()
        .map(|s| s.keys.to_string())
        .collect();
    assert!(keys.iter().any(|k| k == "b"));
}

#[test]
fn a_configured_app_has_only_the_modules_that_are_on_and_the_fold_the_file_says() {
    use sysdeck_core::config::Config;
    let all = App::new().panels().len();
    let mut config = Config {
        folded: true,
        ..Config::default()
    };
    if let Some(first) = App::new().panels().first().map(|p| p.id()) {
        config.set_enabled(first, false);
    }
    let startup = crate::startup::Startup {
        config,
        problem: None,
        store: None,
    };
    let app = App::configured(startup);
    assert!(app.is_folded());
    let settings = usize::from(cfg!(feature = "settings"));
    assert_eq!(app.panels().len(), all.saturating_sub(1) + settings);
}

#[tokio::test]
async fn the_fold_is_written_to_the_file_when_there_is_one() {
    use sysdeck_core::config::Store;
    let dir = std::env::temp_dir().join(format!("sysdeck-fold-{}", std::process::id()));
    let store = Store::at(dir.join("config.toml"));
    let mut app = App::with_panels(vec![fake("a").0]);
    assert!(
        app.handle_key(KeyCode::Char('b')).is_empty(),
        "no file, no work"
    );
    app.store = Some(store.clone());
    let mut jobs = app.handle_key(KeyCode::Char('b'));
    assert_eq!(jobs.len(), 1);
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    jobs.remove(0).into_future(tx).await;
    assert!(!store.load().config.folded, "the second press unfolded it");
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    app.handle_key(KeyCode::Char('b'))
        .remove(0)
        .into_future(tx)
        .await;
    assert!(store.load().config.folded);
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(feature = "settings")]
#[test]
fn the_settings_panel_is_the_last_one_and_knows_the_modules_that_are_off() {
    use sysdeck_core::config::Config;
    let mut config = Config::default();
    config.set_enabled("settings", false);
    let startup = crate::startup::Startup {
        config,
        problem: None,
        store: None,
    };
    let app = App::configured(startup);
    assert_eq!(app.panels().last().map(|p| p.id()), Some("settings"));
}
