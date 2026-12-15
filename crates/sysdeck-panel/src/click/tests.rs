use super::*;

#[test]
fn what_is_added_is_taken_once_in_order() {
    clear();
    add(Rect::new(0, 0, 3, 1), [KeyCode::Enter]);
    add(Rect::new(5, 0, 3, 1), [KeyCode::Down, KeyCode::Right]);

    let taken = take();

    assert_eq!(taken.len(), 2);
    assert_eq!(taken[1].keys, [KeyCode::Down, KeyCode::Right]);
    assert!(take().is_empty());
}

#[test]
fn clearing_forgets_it() {
    add(Rect::new(0, 0, 3, 1), [KeyCode::Enter]);

    clear();

    assert!(take().is_empty());
}

#[test]
fn an_empty_area_is_not_kept() {
    clear();
    add(Rect::new(0, 0, 0, 1), [KeyCode::Enter]);
    add(Rect::new(0, 0, 3, 0), [KeyCode::Enter]);

    assert!(take().is_empty());
}

#[test]
fn a_frame_cannot_keep_more_than_the_limit() {
    clear();
    for _ in 0..MAX + 10 {
        add(Rect::new(0, 0, 1, 1), [KeyCode::Enter]);
    }

    assert_eq!(take().len(), MAX);
}

#[test]
fn the_keys_to_a_row_go_down_or_up_by_the_distance() {
    assert_eq!(moves(1, 3), [KeyCode::Down, KeyCode::Down]);
    assert_eq!(moves(3, 1), [KeyCode::Up, KeyCode::Up]);
    assert!(moves(2, 2).is_empty());
}

#[test]
fn each_row_says_how_to_reach_it_and_the_ones_that_flip_say_to_change_it() {
    clear();

    rows(Rect::new(10, 5, 20, 4), 1, 4, 0, |at| at != 2);
    let regions = take();

    let found: Vec<(u16, Vec<KeyCode>)> =
        regions.iter().map(|r| (r.area.y, r.keys.clone())).collect();
    assert_eq!(
        found,
        [
            (6, vec![KeyCode::Right]),
            (7, vec![KeyCode::Down, KeyCode::Right]),
            (8, vec![KeyCode::Down, KeyCode::Down]),
        ],
        "the fourth row would be past the box"
    );
}

#[test]
fn a_row_under_the_cursor_that_does_not_flip_says_nothing() {
    clear();

    rows(Rect::new(0, 0, 20, 10), 0, 2, 0, |_| false);

    assert_eq!(take().len(), 1);
}

#[test]
fn each_shown_row_of_a_list_moves_the_cursor_and_the_chosen_one_presses_enter() {
    clear();

    list(Rect::new(4, 2, 30, 3), 5, 20, 6);
    let regions = take();

    let found: Vec<(u16, Vec<KeyCode>)> =
        regions.iter().map(|r| (r.area.y, r.keys.clone())).collect();
    assert_eq!(
        found,
        [
            (2, vec![KeyCode::Up]),
            (3, vec![KeyCode::Enter]),
            (4, vec![KeyCode::Down]),
        ]
    );
}

#[test]
fn rows_with_headings_between_them_are_found_by_their_own_lines() {
    clear();

    // Rows 0 and 1 are on lines 1 and 2; a heading on line 3; row 2 is on line 5.
    lines_of_rows(Rect::new(0, 10, 30, 6), 0, &[1, 2, 5], 1);
    let found: Vec<(u16, Vec<KeyCode>)> =
        take().iter().map(|r| (r.area.y, r.keys.clone())).collect();

    assert_eq!(
        found,
        [
            (11, vec![KeyCode::Up]),
            (12, vec![KeyCode::Enter]),
            (15, vec![KeyCode::Down]),
        ]
    );
}

#[test]
fn rows_scrolled_out_of_view_say_nothing() {
    clear();

    // Three lines are shown, 3 to 5: line 1 is above them and line 9 below.
    lines_of_rows(Rect::new(0, 0, 30, 3), 3, &[1, 4, 5, 9], 1);
    let rows: Vec<u16> = take().iter().map(|r| r.area.y).collect();

    assert_eq!(
        rows,
        [1, 2],
        "lines 4 and 5 are on the second and third rows"
    );
}

#[test]
fn a_list_shorter_than_its_area_only_has_the_rows_it_has() {
    clear();

    list(Rect::new(0, 0, 30, 10), 0, 2, 0);

    assert_eq!(take().len(), 2);
}

#[test]
fn an_empty_list_says_nothing() {
    clear();

    list(Rect::new(0, 0, 30, 10), 0, 0, 0);

    assert!(take().is_empty());
}

#[test]
fn a_region_has_its_edges() {
    let region = Region {
        area: Rect::new(2, 3, 4, 1),
        keys: vec![],
    };

    assert!(region.contains(2, 3));
    assert!(region.contains(5, 3));
    assert!(!region.contains(6, 3));
    assert!(!region.contains(2, 4));
    assert!(!region.contains(1, 3));
}

#[test]
fn the_one_drawn_last_is_the_one_found() {
    let under = Region {
        area: Rect::new(0, 0, 10, 10),
        keys: vec![KeyCode::Char('a')],
    };
    let over = Region {
        area: Rect::new(2, 2, 3, 1),
        keys: vec![KeyCode::Char('b')],
    };
    let regions = [under, over];

    assert_eq!(topmost(&regions, 3, 2).unwrap().keys, [KeyCode::Char('b')]);
    assert_eq!(topmost(&regions, 8, 8).unwrap().keys, [KeyCode::Char('a')]);
    assert!(topmost(&regions, 20, 20).is_none());
}
