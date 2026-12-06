use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::fake::fake;

fn press(app: &mut App, code: KeyCode) {
    let _ = app.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE));
}

#[test]
fn hash_shows_what_the_selected_panel_says_and_y_copies_it() {
    let (panel, log) = fake("system");
    log.borrow_mut().nixos = Some("time.timeZone = \"UTC\";\n".into());
    let mut app = App::with_panels(vec![panel]);
    press(&mut app, KeyCode::Char('#'));
    assert_eq!(
        app.nix_modal_mut().1.text(),
        Some("time.timeZone = \"UTC\";\n")
    );
    assert_eq!(
        app.take_clipboard(),
        None,
        "nothing is copied by opening it"
    );
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(
        app.take_clipboard().as_deref(),
        Some("time.timeZone = \"UTC\";\n")
    );
    assert_eq!(app.take_clipboard(), None, "taken once");
}

#[test]
fn a_panel_with_nothing_still_opens_the_modal_to_say_so() {
    let (panel, _) = fake("system");
    let mut app = App::with_panels(vec![panel]);
    press(&mut app, KeyCode::Char('#'));
    let (_, modal) = app.nix_modal_mut();
    assert!(modal.is_open() && modal.text().is_none());
}

#[test]
fn while_it_is_open_no_key_reaches_the_panel_and_the_mouse_is_released() {
    let (panel, log) = fake("system");
    log.borrow_mut().mouse_wanted = true;
    let mut app = App::with_panels(vec![panel]);
    press(&mut app, KeyCode::Enter);
    assert!(app.wants_mouse());
    press(&mut app, KeyCode::Char('#'));
    let before = log.borrow().keys.len();
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(log.borrow().keys.len(), before);
    assert!(!app.wants_mouse());
    press(&mut app, KeyCode::Esc);
    assert!(app.wants_mouse());
}

#[test]
fn a_panel_that_takes_typed_text_gets_the_hash_as_text() {
    let (panel, log) = fake("files");
    log.borrow_mut().capturing = true;
    let mut app = App::with_panels(vec![panel]);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('#'));
    assert!(!app.nix_modal_mut().1.is_open());
    assert_eq!(
        log.borrow().events.last().map(|e| e.code),
        Some(KeyCode::Char('#'))
    );
}

#[test]
fn a_panel_with_a_reason_for_having_nothing_gives_it_to_the_modal() {
    let (panel, log) = fake("display");
    log.borrow_mut().nixos_note = Some("The brightness is kept by systemd.".into());
    let mut app = App::with_panels(vec![panel]);
    press(&mut app, KeyCode::Char('#'));
    let (_, modal) = app.nix_modal_mut();
    assert!(modal.text().is_none());
    assert_eq!(modal.note(), Some("The brightness is kept by systemd."));
}
