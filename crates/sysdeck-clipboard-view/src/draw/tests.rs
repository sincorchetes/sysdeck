use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::clipboard_settings::ClipboardSettings;
use sysdeck_panel::PanelView;

use super::*;
use crate::client::Snapshot;

fn screen(panel: &mut ClipboardPanel, height: u16) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(140, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn with(rows: Vec<(u64, String, bool)>, paused: bool) -> ClipboardPanel {
    let mut panel = ClipboardPanel::new(ClipboardSettings::default());
    panel.asked = true;
    panel.now = Some(Snapshot { rows, paused });
    panel
}

#[test]
fn the_entries_are_listed_with_their_labels_and_the_state() {
    let mut panel = with(
        vec![(1, "hello".into(), false), (2, "IMAGE 10×10".into(), true)],
        false,
    );
    let text = screen(&mut panel, 12);
    assert!(
        text.contains("hello") && text.contains("IMAGE 10×10"),
        "{text}"
    );
    assert!(text.contains("Keeping what is copied"), "{text}");
    assert!(text.contains("Keeps 50 entries"), "{text}");
    assert!(text.contains("the menu lists 10"), "{text}");
    assert!(text.contains("images kept"), "{text}");
    assert!(text.contains("up to 1024 KiB"), "{text}");
    assert!(text.contains("up to 16 MiB"), "{text}");
}

#[test]
fn a_paused_history_and_an_empty_one_say_so() {
    let text = screen(&mut with(vec![], true), 8);
    assert!(text.contains("Paused, nothing new is kept"), "{text}");
    assert!(text.contains("The history is empty"), "{text}");
}

#[test]
fn a_service_that_does_not_run_is_told_and_images_off_is_shown() {
    let mut panel = ClipboardPanel::new(ClipboardSettings {
        images: Some(false),
        ..ClipboardSettings::default()
    });
    panel.asked = true;
    let text = screen(&mut panel, 8);
    assert!(text.contains("is not running"), "{text}");
    assert!(text.contains("images not kept"), "{text}");
    assert!(!text.contains("Keeping what is copied"), "{text}");
}

#[test]
fn a_label_from_the_bus_is_drawn_without_control_characters_and_cut() {
    let mut panel = with(
        vec![(1, format!("a\u{1b}[2Jb{}", "x".repeat(400)), false)],
        false,
    );
    let text = screen(&mut panel, 8);
    assert!(text.contains("a [2Jb"), "{text}");
    assert!(!text.contains('\u{1b}'));
    assert!(
        !text.contains(&"x".repeat(MOST_LABEL)),
        "cut at {MOST_LABEL}"
    );
}

#[test]
fn the_last_action_is_told_in_the_footer_and_a_long_list_keeps_the_cursor_in_view() {
    let rows = (0..30).map(|n| (n, format!("entry {n}"), false)).collect();
    let mut panel = with(rows, false);
    panel.cursor = 29;
    panel.notice = Some(("Deleted".into(), true));
    let text = screen(&mut panel, 10);
    assert!(
        text.contains("entry 29") && text.contains("Deleted"),
        "{text}"
    );
    assert!(!text.contains("entry 0 "), "{text}");
}
