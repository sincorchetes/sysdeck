use crate::fixtures::{press, shown, typed};
use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

fn on(name: &str) -> crate::panel::MimePanel {
    let mut panel = shown();
    panel.cursor = panel
        .visible
        .iter()
        .position(|&p| name_at(&panel, p) == name)
        .unwrap();
    panel
}

fn name_at(panel: &crate::panel::MimePanel, place: usize) -> String {
    panel.loaded().unwrap().rows[place].name.clone()
}

fn current(panel: &crate::panel::MimePanel) -> String {
    panel.current().unwrap().name.clone()
}

#[test]
fn the_cursor_goes_through_the_types_and_stops_at_both_ends() {
    let mut panel = shown();
    press(&mut panel, &[KeyCode::Up, KeyCode::Char('k')]);
    assert_eq!(panel.cursor, 0);
    press(&mut panel, &[KeyCode::Down, KeyCode::Char('j')]);
    assert_eq!(current(&panel), "text/html");
    press(&mut panel, &[KeyCode::End]);
    assert_eq!(current(&panel), "text/plain");
    press(&mut panel, &[KeyCode::Down]);
    assert_eq!(panel.cursor, 3);
    press(&mut panel, &[KeyCode::Home]);
    assert_eq!(panel.cursor, 0);
    press(&mut panel, &[KeyCode::PageDown]);
    assert_eq!(panel.cursor, 3);
    press(&mut panel, &[KeyCode::PageUp]);
    assert_eq!(panel.cursor, 0);
}

#[test]
fn a_key_outside_the_work_area_does_nothing() {
    let mut panel = shown();
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.cursor, 0);
    assert!(!panel.captures_text());
}

#[test]
fn typing_a_filter_waits_for_enter_to_apply_it() {
    let mut panel = shown();
    press(&mut panel, &[KeyCode::Char('/')]);
    assert!(panel.captures_text());
    press(&mut panel, &typed("PNG"));
    assert_eq!(panel.visible.len(), 4, "not applied yet");
    press(&mut panel, &[KeyCode::Char('x'), KeyCode::Backspace]);
    assert_eq!(panel.draft, "PNG");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(!panel.captures_text());
    assert_eq!(panel.filter, "PNG");
    assert_eq!(panel.visible.len(), 1);
    assert_eq!(current(&panel), "image/png");
}

#[test]
fn the_filter_looks_at_the_type_the_description_and_the_application() {
    let mut panel = shown();
    for (text, found) in [
        ("html document", "text/html"),
        ("viewer", "image/png"),
        ("PLAIN", "text/plain"),
    ] {
        press(&mut panel, &[KeyCode::Char('/')]);
        press(&mut panel, &[KeyCode::Backspace; 20]);
        press(&mut panel, &typed(text));
        press(&mut panel, &[KeyCode::Enter]);
        assert_eq!(panel.visible.len(), 1, "{text}");
        assert_eq!(current(&panel), found);
    }
}

#[test]
fn escape_clears_the_filter_and_keeps_the_cursor_on_the_type() {
    let mut panel = shown();
    press(&mut panel, &[KeyCode::Char('/')]);
    press(&mut panel, &typed("png"));
    press(
        &mut panel,
        &[KeyCode::Enter, KeyCode::Char('/'), KeyCode::Esc],
    );
    assert!(!panel.captures_text());
    assert_eq!((panel.filter.as_str(), panel.draft.as_str()), ("", ""));
    assert_eq!(panel.visible.len(), 4);
    assert_eq!(current(&panel), "image/png");
}

#[test]
fn typing_again_starts_from_the_applied_filter_and_is_bounded() {
    let mut panel = shown();
    press(&mut panel, &[KeyCode::Char('/')]);
    press(&mut panel, &typed("png"));
    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('/')]);
    assert_eq!(panel.draft, "png");
    press(&mut panel, &typed(&"z".repeat(100)));
    assert_eq!(panel.draft.chars().count(), super::MOST_FILTER);
    press(&mut panel, &[KeyCode::Char('\u{7}'), KeyCode::Tab]);
    assert_eq!(panel.draft.chars().count(), super::MOST_FILTER);
    assert!(!panel.draft.contains('\u{7}'));
}

#[test]
fn a_filter_that_matches_nothing_leaves_a_list_that_keys_survive() {
    let mut panel = shown();
    press(&mut panel, &[KeyCode::Char('/')]);
    press(&mut panel, &typed("nothing like it"));
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.visible.is_empty() && panel.current().is_none());
    let asked = press(
        &mut panel,
        &[
            KeyCode::Down,
            KeyCode::End,
            KeyCode::Enter,
            KeyCode::Char('x'),
            KeyCode::Char('a'),
        ],
    );
    assert_eq!((asked, panel.cursor, panel.picker.is_none()), (0, 0, true));
}

#[test]
fn enter_a_and_d_open_the_picker_for_the_type_and_escape_closes_it() {
    for (key, title) in [
        (KeyCode::Enter, "Default"),
        (KeyCode::Char('a'), "Add"),
        (KeyCode::Char('d'), "Remove"),
    ] {
        let mut panel = on("text/html");
        assert_eq!(press(&mut panel, &[key]), 0);
        let picker = panel.picker.as_ref().unwrap();
        assert_eq!(picker.mime, "text/html", "{title}");
        assert!(panel.captures_text());
        press(&mut panel, &[KeyCode::Esc]);
        assert!(panel.picker.is_none() && !panel.captures_text());
    }
}

#[test]
fn a_type_nothing_opens_says_so_instead_of_opening_the_picker() {
    let mut panel = on("audio/mpeg");
    for key in [KeyCode::Enter, KeyCode::Char('a'), KeyCode::Char('d')] {
        panel.notice = None;
        press(&mut panel, &[key]);
        assert!(panel.picker.is_none());
        assert_eq!(panel.notice.as_ref().map(|n| n.1), Some(false));
    }
}

#[test]
fn without_folders_no_key_asks_for_a_job() {
    let mut panel = on("text/html");
    assert_eq!(
        press(&mut panel, &[KeyCode::Char('x'), KeyCode::Char('r')]),
        0
    );
    press(&mut panel, &[KeyCode::Enter, KeyCode::Enter]);
    assert!(panel.picker.is_none());
}
