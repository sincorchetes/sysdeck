use super::*;

fn snapshot(labels: &[&str], paused: bool) -> Snapshot {
    Snapshot {
        rows: labels
            .iter()
            .enumerate()
            .map(|(place, label)| (place as u64 + 10, (*label).to_owned(), false))
            .collect(),
        paused,
    }
}

fn panel_with(labels: &[&str]) -> ClipboardPanel {
    let mut panel = ClipboardPanel::new(ClipboardSettings::default());
    told(
        &mut panel,
        Act::Refresh,
        Some(true),
        Some(snapshot(labels, false)),
    );
    panel
}

fn told(panel: &mut ClipboardPanel, act: Act, done: Option<bool>, now: Option<Snapshot>) {
    panel.apply(Box::new((act, Answer { done, now })));
}

fn press(panel: &mut ClipboardPanel, code: KeyCode) -> usize {
    panel.handle_key(code, Focus::Work).len()
}

#[test]
fn opening_asks_for_the_history() {
    let mut panel = ClipboardPanel::new(ClipboardSettings::default());
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.asked);
}

#[test]
fn the_cursor_goes_through_the_entries_and_stops_at_both_ends() {
    let mut panel = panel_with(&["a", "b", "c"]);
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor, 0);
    for _ in 0..5 {
        press(&mut panel, KeyCode::Char('j'));
    }
    assert_eq!(panel.cursor, 2);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.cursor, 0);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.cursor, 2);
    press(&mut panel, KeyCode::PageUp);
    assert_eq!(panel.cursor, 0);
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(panel.cursor, 2);
}

#[test]
fn an_action_on_an_entry_needs_one_and_keys_outside_the_work_area_do_nothing() {
    let mut empty = panel_with(&[]);
    assert_eq!(press(&mut empty, KeyCode::Enter), 0);
    assert_eq!(press(&mut empty, KeyCode::Char('d')), 0);
    let mut panel = panel_with(&["a"]);
    assert_eq!(press(&mut panel, KeyCode::Enter), 1);
    assert_eq!(press(&mut panel, KeyCode::Char('d')), 1);
    assert_eq!(press(&mut panel, KeyCode::Char('C')), 1);
    assert_eq!(press(&mut panel, KeyCode::Char('p')), 1);
    assert_eq!(press(&mut panel, KeyCode::Char('r')), 1);
    assert_eq!(press(&mut panel, KeyCode::Char('x')), 0);
    assert!(panel.handle_key(KeyCode::Enter, Focus::Sidebar).is_empty());
}

#[test]
fn the_entry_is_pinned_by_its_id_and_pause_goes_the_other_way() {
    let mut panel = panel_with(&["a", "b"]);
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.chosen(), Some(11));
    told(
        &mut panel,
        Act::Refresh,
        None,
        Some(snapshot(&["a", "b"], true)),
    );
    assert!(panel.now.as_ref().unwrap().paused);
}

#[test]
fn what_an_action_said_is_told_and_a_failure_is_not_a_success() {
    let mut panel = panel_with(&["a"]);
    for (act, ok, text, good) in [
        (Act::Select(10), true, "Put back on the clipboard", true),
        (Act::Delete(10), true, "Deleted", true),
        (Act::Clear, true, "The history was cleared", true),
        (Act::Pause(true), true, "Paused", true),
        (Act::Pause(false), true, "Resumed", true),
        (Act::Delete(10), false, "That could not be done", false),
    ] {
        told(&mut panel, act, Some(ok), Some(snapshot(&["a"], false)));
        let (said, went_well) = panel.notice.clone().unwrap();
        assert!(said.starts_with(text), "{said}");
        assert_eq!(went_well, good);
    }
    told(&mut panel, Act::Refresh, None, None);
    assert_eq!(panel.notice, None);
    assert!(panel.now.is_none());
}

#[test]
fn the_cursor_stays_inside_a_shorter_history_and_a_foreign_message_is_ignored() {
    let mut panel = panel_with(&["a", "b", "c"]);
    press(&mut panel, KeyCode::End);
    told(
        &mut panel,
        Act::Delete(12),
        Some(true),
        Some(snapshot(&["a"], false)),
    );
    assert_eq!(panel.cursor, 0);
    panel.apply(Box::new(7_u8));
    assert_eq!(panel.len(), 1);
}

#[test]
fn every_key_of_a_direction_moves_and_the_panel_names_its_keys() {
    let mut panel = panel_with(&["a", "b", "c"]);
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.cursor, 1);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.cursor, 2);
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.cursor, 1);
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor, 0);
    rust_i18n::set_locale("en-US");
    assert_eq!(panel.title(), "Clipboard");
    assert!(panel.help().contains("Enter: put back"));
    let keys = panel.shortcuts();
    assert_eq!(keys.len(), 1);
}

#[test]
fn pausing_asks_for_the_other_state_and_each_key_asks_for_its_own_action() {
    let mut panel = panel_with(&["a", "b"]);
    assert_eq!(panel.wanted(KeyCode::Char('p')), Some(Act::Pause(true)));
    told(
        &mut panel,
        Act::Refresh,
        None,
        Some(snapshot(&["a", "b"], true)),
    );
    assert_eq!(panel.wanted(KeyCode::Char('p')), Some(Act::Pause(false)));
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.wanted(KeyCode::Enter), Some(Act::Select(11)));
    assert_eq!(panel.wanted(KeyCode::Char('d')), Some(Act::Delete(11)));
    assert_eq!(panel.wanted(KeyCode::Char('C')), Some(Act::Clear));
    assert_eq!(panel.wanted(KeyCode::Char('r')), Some(Act::Refresh));
    assert_eq!(panel.wanted(KeyCode::Char('x')), None);
}
