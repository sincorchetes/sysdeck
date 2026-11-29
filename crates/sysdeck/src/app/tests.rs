use sysdeck_core::{dbus::UnitState, firewall::Backend, netfilter::Verdict};

use super::*;

fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.handle_key(*code);
    }
}

/// An app showing the Firewall panel (one step up from the first panel, which wraps).
fn on_firewall() -> App {
    let mut app = App::new();
    app.prev();
    app
}

fn a_rule() -> Rule {
    Rule {
        family: "ip".into(),
        table: "filter".into(),
        chain: "input".into(),
        iif: None,
        oif: None,
        not_iif: None,
        not_oif: None,
        protocol: None,
        dport: None,
        verdict: Verdict::Accept,
        packets: 0,
        bytes: 0,
    }
}

// --- navigation ---

#[test]
fn starts_on_the_first_panel_with_the_sidebar_focused() {
    let app = App::new();
    assert_eq!(app.selected(), Panel::Bluetooth);
    assert_eq!(app.focus(), Focus::Sidebar);
    assert_eq!(app.scroll(), 0);
}

#[test]
fn next_advances_and_wraps() {
    let mut app = App::new();
    app.next();
    assert_eq!(app.selected(), Panel::Wifi);
    for _ in 0..5 {
        app.next();
    }
    assert_eq!(app.selected(), Panel::Bluetooth);
}

#[test]
fn prev_wraps_to_last() {
    let mut app = App::new();
    app.prev();
    assert_eq!(app.selected(), Panel::Firewall);
    app.prev();
    assert_eq!(app.selected(), Panel::Audio);
}

#[test]
fn down_keys_select_next_panel() {
    for code in [KeyCode::Down, KeyCode::Char('j')] {
        let mut app = App::new();
        app.handle_key(code);
        assert_eq!(app.selected(), Panel::Wifi, "{code:?}");
    }
}

#[test]
fn up_keys_select_previous_panel() {
    for code in [KeyCode::Up, KeyCode::Char('k')] {
        let mut app = App::new();
        app.handle_key(code);
        assert_eq!(app.selected(), Panel::Firewall, "{code:?}");
    }
}

#[test]
fn quit_sets_flag() {
    let mut app = App::new();
    assert!(!app.should_quit);
    app.quit();
    assert!(app.should_quit);
}

#[test]
fn q_quits_from_anywhere_and_esc_quits_from_the_sidebar() {
    for (focus_keys, quit_key) in [
        (vec![], KeyCode::Char('q')),
        (vec![], KeyCode::Esc),
        (vec![KeyCode::Enter], KeyCode::Char('q')),
    ] {
        let mut app = App::new();
        press(&mut app, &focus_keys);
        app.handle_key(quit_key);
        assert!(app.should_quit, "{quit_key:?} after {focus_keys:?}");
    }
}

#[test]
fn other_keys_change_nothing() {
    let mut app = App::new();
    assert_eq!(app.handle_key(KeyCode::Char('x')), None);
    assert_eq!(app.selected(), Panel::Bluetooth);
    assert!(!app.should_quit);
}

// --- focus and scrolling ---

#[test]
fn open_keys_move_the_focus_to_the_work_area() {
    for code in [KeyCode::Enter, KeyCode::Right, KeyCode::Char('l')] {
        let mut app = App::new();
        app.handle_key(code);
        assert_eq!(app.focus(), Focus::Work, "{code:?}");
    }
}

#[test]
fn back_keys_return_to_the_sidebar_and_esc_does_not_quit_from_the_work_area() {
    for code in [KeyCode::Esc, KeyCode::Left, KeyCode::Char('h')] {
        let mut app = App::new();
        app.handle_key(KeyCode::Enter);
        app.handle_key(code);
        assert_eq!(app.focus(), Focus::Sidebar, "{code:?}");
        assert!(!app.should_quit, "{code:?}");
    }
}

#[test]
fn arrows_scroll_the_work_area_instead_of_changing_panel() {
    let mut app = App::new();
    app.handle_key(KeyCode::Enter);
    press(
        &mut app,
        &[KeyCode::Down, KeyCode::Char('j'), KeyCode::Down],
    );
    assert_eq!(app.scroll(), 3);
    assert_eq!(app.selected(), Panel::Bluetooth);
    press(&mut app, &[KeyCode::Up, KeyCode::Char('k')]);
    assert_eq!(app.scroll(), 1);
}

#[test]
fn scrolling_up_stops_at_the_top() {
    let mut app = App::new();
    app.handle_key(KeyCode::Enter);
    press(&mut app, &[KeyCode::Up, KeyCode::Up]);
    assert_eq!(app.scroll(), 0);
}

#[test]
fn pages_scroll_ten_lines_and_stop_at_the_top() {
    let mut app = App::new();
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::PageDown);
    app.handle_key(KeyCode::PageDown);
    assert_eq!(app.scroll(), 20);
    app.handle_key(KeyCode::PageUp);
    assert_eq!(app.scroll(), 10);
    press(&mut app, &[KeyCode::PageUp, KeyCode::PageUp]);
    assert_eq!(app.scroll(), 0);
}

#[test]
fn clamp_scroll_never_goes_past_the_limit() {
    let mut app = App::new();
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::PageDown);
    app.clamp_scroll(4);
    assert_eq!(app.scroll(), 4);
    app.clamp_scroll(100);
    assert_eq!(app.scroll(), 4);
}

#[test]
fn changing_panel_resets_the_scroll() {
    let mut app = App::new();
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::PageDown);
    app.handle_key(KeyCode::Esc);
    app.handle_key(KeyCode::Down);
    assert_eq!(app.scroll(), 0);
}

mod loading;
mod tabs;
