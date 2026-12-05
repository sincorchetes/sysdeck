use super::*;
use crate::model::Boot;
use crate::model::{Level, Window};
use crate::{
    model::Priority,
    testing::{entry, loaded, page, press, run, sent, type_text},
};

fn tail(panel: &LogsPanel, entries: Vec<Entry>) -> Message {
    Message::Tail {
        generation: panel.generation,
        entries,
    }
}

#[test]
fn opening_asks_for_the_newest_entries_once_and_shows_them_with_the_cursor_on_the_last() {
    let mut panel = LogsPanel::new();
    assert_eq!(panel.state, State::Idle);
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty(), "the job is started once");
    assert_eq!(panel.state, State::Loading);
    let mut ready = loaded(run(1, 5), false);
    assert_eq!(ready.state, State::Ready);
    assert_eq!((ready.entries.len(), ready.selected), (5, 4));
    assert!(sent(&mut ready).is_empty());
}

#[test]
fn a_reload_asks_with_a_new_number_and_what_comes_back_with_an_old_one_is_dropped() {
    let mut panel = loaded(run(1, 3), false);
    let old = panel.generation;
    press(&mut panel, KeyCode::Char('p'));
    assert_eq!(panel.filter.level, Level::All);
    let requests = sent(&mut panel);
    assert!(matches!(&requests[..], [Request::Load { generation, .. }] if *generation == old + 1));
    assert!(panel.entries.is_empty() && panel.state == State::Loading);
    panel.apply(Box::new(Message::Page {
        generation: old,
        page: page(run(50, 2), true),
        older: false,
    }));
    assert!(
        panel.entries.is_empty(),
        "an answer to what was asked before"
    );
    panel.apply(Box::new(Message::Page {
        generation: old + 1,
        page: page(run(60, 2), true),
        older: false,
    }));
    assert_eq!(panel.entries.len(), 2);
}

#[test]
fn each_filter_key_changes_its_filter_and_reloads() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Char('b'));
    assert_eq!(panel.filter.boot, Boot::All);
    press(&mut panel, KeyCode::Char('b'));
    assert_eq!(panel.filter.boot, Boot::Current);
    press(&mut panel, KeyCode::Char('s'));
    assert_eq!(panel.filter.window, Window::Week);
    assert_eq!(sent(&mut panel).len(), 3);
}

#[test]
fn a_unit_and_a_text_are_typed_in_boxes_that_take_every_key_and_a_dash_clears_them() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Char('u'));
    assert!(panel.captures_text());
    type_text(&mut panel, "sshd.service");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.filter.unit.as_deref(), Some("sshd.service"));
    assert!(!panel.captures_text());
    press(&mut panel, KeyCode::Char('/'));
    type_text(&mut panel, "refused");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.filter.text.as_deref(), Some("refused"));
    // The list of units, then a load for each filter.
    assert_eq!(sent(&mut panel).len(), 3);
    press(&mut panel, KeyCode::Char('/'));
    for _ in 0..7 {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "-");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.filter.text, None);
}

#[test]
fn a_box_that_is_cancelled_changes_nothing_and_a_unit_that_is_not_a_name_is_not_taken() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Char('u'));
    type_text(&mut panel, "x");
    press(&mut panel, KeyCode::Esc);
    assert_eq!(panel.filter.unit, None);
    assert!(matches!(&sent(&mut panel)[..], [Request::Units(_)]));
    press(&mut panel, KeyCode::Char('u'));
    type_text(&mut panel, "a b;rm");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        panel.filter.unit.as_deref(),
        Some("abrm"),
        "only plain characters make a unit: the others are not taken"
    );
}

#[test]
fn a_unit_is_picked_from_the_list_the_journal_gave() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Char('u'));
    assert!(matches!(&sent(&mut panel)[..], [Request::Units(_)]));
    panel.apply(Box::new(Message::Units(vec![
        "cron.service".into(),
        "nginx.service".into(),
        "sshd.service".into(),
    ])));
    // "any" is first, so the second row is the first unit.
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.filter.unit.as_deref(), Some("nginx.service"));
    assert!(matches!(&sent(&mut panel)[..], [Request::Load { .. }]));

    // The list starts on the unit that is shown, and "any" clears it.
    press(&mut panel, KeyCode::Char('u'));
    panel.apply(Box::new(Message::Units(vec!["nginx.service".into()])));
    press(&mut panel, KeyCode::Up);
    press(&mut panel, KeyCode::Up);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.filter.unit, None);
}

#[test]
fn going_up_from_the_first_entry_asks_for_older_ones_once_and_they_go_before_it() {
    let mut panel = loaded(run(10, 4), false);
    press(&mut panel, KeyCode::Home);
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Char('k'));
    let requests = sent(&mut panel);
    assert!(
        matches!(&requests[..], [Request::Follow(false), Request::Older { before, .. }] | [Request::Older { before, .. }, Request::Follow(false)] if before.cursor == "cursor-10"),
        "{requests:?}"
    );
    assert!(panel.loading_older);
    panel.apply(Box::new(Message::Page {
        generation: panel.generation,
        page: page(run(1, 3), true),
        older: true,
    }));
    assert_eq!(panel.entries.len(), 7);
    assert_eq!(panel.entries[0].message, "message 1");
    assert_eq!(
        panel.entries[panel.selected].message, "message 10",
        "the cursor stays on the same entry"
    );
    assert!(panel.exhausted && !panel.loading_older);
    press(&mut panel, KeyCode::Home);
    press(&mut panel, KeyCode::Char('k'));
    assert!(sent(&mut panel).is_empty(), "nothing is older");
}

#[test]
fn what_is_new_goes_at_the_end_and_the_cursor_follows_only_while_it_is_at_the_bottom() {
    let mut panel = loaded(run(1, 3), false);
    let message = tail(&panel, run(4, 2));
    panel.apply(Box::new(message));
    assert_eq!((panel.entries.len(), panel.selected), (5, 4));
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Char('k'));
    assert!(!panel.follow, "reading upwards stops following");
    let at = panel.selected;
    let message = tail(&panel, run(6, 1));
    panel.apply(Box::new(message));
    assert_eq!((panel.entries.len(), panel.selected), (6, at));
}

#[test]
fn f_follows_again_and_brings_the_cursor_to_the_newest() {
    let mut panel = loaded(run(1, 5), false);
    press(&mut panel, KeyCode::Char('f'));
    assert!(!panel.follow);
    press(&mut panel, KeyCode::Home);
    press(&mut panel, KeyCode::Char('f'));
    assert!(panel.follow);
    assert_eq!(panel.selected, 4);
    let requests = sent(&mut panel);
    assert!(
        requests.contains(&Request::Follow(true)) && requests.contains(&Request::Follow(false))
    );
}

#[test]
fn only_so_many_entries_are_kept_and_the_oldest_go_first() {
    let mut panel = loaded(run(1, 3), false);
    let big = run(10, u64::try_from(MOST_KEPT).unwrap());
    let message = tail(&panel, big);
    panel.apply(Box::new(message));
    assert_eq!(panel.entries.len(), MOST_KEPT);
    assert_eq!(
        panel.entries.last().unwrap().message,
        format!("message {}", 10 + MOST_KEPT - 1)
    );
    assert_eq!(
        panel.entries[0].message, "message 10",
        "the three old ones went"
    );
}

#[test]
fn far_back_in_the_past_the_newest_go_and_following_stops() {
    let mut panel = loaded(run(10_000, u64::try_from(MOST_KEPT).unwrap() - 2), false);
    panel.loading_older = true;
    panel.apply(Box::new(Message::Page {
        generation: panel.generation,
        page: page(run(1, 10), false),
        older: true,
    }));
    assert_eq!(panel.entries.len(), MOST_KEPT);
    assert!(!panel.follow);
    assert_eq!(panel.entries[0].message, "message 1");
}

#[test]
fn enter_opens_every_field_of_the_entry_and_esc_closes_it_and_the_box_takes_the_keys() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.detail.is_some() && panel.captures_text());
    press(&mut panel, KeyCode::Char('p'));
    assert_eq!(
        panel.filter.level,
        Level::Info,
        "keys do not reach the list while the detail is open"
    );
    press(&mut panel, KeyCode::Esc);
    assert!(panel.detail.is_none() && !panel.captures_text());
}

#[test]
fn a_journal_that_cannot_be_read_is_kept_as_a_failure_and_r_tries_again() {
    let mut panel = loaded(run(1, 1), false);
    panel.apply(Box::new(Message::Trouble {
        generation: panel.generation,
        trouble: Trouble::Unreadable,
    }));
    assert_eq!(panel.state, State::Failed(Trouble::Unreadable));
    press(&mut panel, KeyCode::Char('r'));
    assert_eq!(panel.state, State::Loading);
    assert_eq!(sent(&mut panel).len(), 1);
}

#[test]
fn keys_with_the_focus_on_the_sidebar_and_messages_of_others_are_ignored() {
    let mut panel = loaded(run(1, 3), false);
    assert!(
        panel
            .handle_key(KeyCode::Char('p'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.filter.level, Level::Info);
    panel.apply(Box::new(7_u8));
    assert_eq!(panel.entries.len(), 3);
    assert_eq!(entry(1, 6, "a", "b").priority, Priority(6));
}

#[test]
fn the_wheel_moves_three_at_a_time_and_the_help_lists_the_keys() {
    let mut panel = loaded(run(1, 20), true);
    panel.handle_mouse(MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert_eq!(panel.selected, 16);
    let keys: Vec<_> = panel
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for wanted in ["p", "u", "b", "s", "/", "f", "r"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}

#[test]
fn dates_chosen_look_at_every_boot_and_s_gives_them_up() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Char('d'));
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Enter);
    assert!(panel.filter.range.since.is_some() && panel.filter.range.until.is_none());
    assert_eq!(panel.filter.boot, Boot::All);
    press(&mut panel, KeyCode::Char('s'));
    assert!(panel.filter.range.is_open());
    assert_eq!(panel.filter.window, Window::Day, "back to what it was");
}

#[test]
fn e_asks_for_a_file_and_only_a_full_path_is_sent() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Enter);
    let requests = sent(&mut panel);
    assert!(
        matches!(&requests[..], [Request::Export { path, .. }] if path.is_absolute()),
        "{requests:?}"
    );
    panel.apply(Box::new(Message::Exported(Err("taken".into()))));
    assert!(
        panel
            .notice
            .as_ref()
            .is_some_and(|(text, good)| !good && text.contains("taken"))
    );
    press(&mut panel, KeyCode::Char('e'));
    for _ in 0..80 {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "relative.txt");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
}
