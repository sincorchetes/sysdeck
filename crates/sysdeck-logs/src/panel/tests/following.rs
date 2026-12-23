use super::*;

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
