//! The text filter of the tree, typed with the keys.

use super::{
    rates::{render_at, with_activity},
    *,
};

fn type_keys(panel: &mut TasksPanel, keys: &[KeyCode]) {
    for key in keys {
        panel.handle_key(*key, Focus::Work);
    }
}

fn typed(text: &str) -> Vec<KeyCode> {
    text.chars().map(KeyCode::Char).collect()
}

#[test]
fn slash_in_the_tree_filters_the_tree_and_stays_in_it() {
    let mut panel = with_activity();

    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &typed("busy"));
    type_keys(&mut panel, &[KeyCode::Enter]);

    assert_eq!(panel.view, View::Cgroups);
    assert_eq!(panel.cgroups.filter, "busy");
    assert!(
        panel.processes.filter.is_empty(),
        "the process view keeps its own"
    );
    let screen = render_at(&mut panel, 160);
    assert!(screen.contains("busy.service"), "{screen}");
    assert!(!screen.contains("quiet.service"), "{screen}");
    assert!(screen.contains("Filter: busy"), "{screen}");
}

#[test]
fn while_typing_the_tree_takes_the_keys_and_shows_the_cursor() {
    let mut panel = with_activity();

    type_keys(&mut panel, &[KeyCode::Char('/'), KeyCode::Char('q')]);

    assert!(panel.captures_text());
    assert_eq!(panel.cgroups.filter, "q");
    assert!(render_at(&mut panel, 160).contains("Filter: q▏"));
}

#[test]
fn backspace_removes_a_letter_and_escape_drops_the_filter() {
    let mut panel = with_activity();
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &typed("busyx"));

    type_keys(&mut panel, &[KeyCode::Backspace]);
    assert_eq!(panel.cgroups.filter, "busy");

    type_keys(&mut panel, &[KeyCode::Esc]);
    assert!(panel.cgroups.filter.is_empty());
    assert!(!panel.captures_text());
    assert!(render_at(&mut panel, 160).contains("quiet.service"));
}

#[test]
fn a_filter_nothing_matches_says_so() {
    let mut panel = with_activity();

    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &typed("zzz"));

    let screen = render_at(&mut panel, 160);
    assert!(screen.contains("Nothing matches the filter"), "{screen}");
}

#[test]
fn the_highlight_goes_back_to_the_top_when_the_text_changes() {
    let mut panel = with_activity();
    panel.cgroups.selected = 1;

    type_keys(&mut panel, &[KeyCode::Char('/'), KeyCode::Char('b')]);

    assert_eq!(panel.cgroups.selected, 0);
}

#[test]
fn the_filter_of_the_services_still_opens_the_process_view() {
    let mut panel = TasksPanel::new();

    type_keys(&mut panel, &[KeyCode::Char('/'), KeyCode::Char('x')]);

    assert_eq!(panel.view, View::Processes);
    assert_eq!(panel.processes.filter, "x");
    assert!(panel.cgroups.filter.is_empty());
}
