//! The launcher on screen, and what a click on it does.

use super::*;

#[test]
fn a_click_on_a_result_starts_it() {
    let mut p = launcher();
    screen(&mut p, 60, 12);
    let area = p.list_area;

    click(&mut p, area.x + 3, area.y + 2);

    assert!(matches!(
        sent(&mut p).as_slice(),
        [Request::Act(Action::LaunchTransient { name, .. })] if name == "GIMP"
    ));
}

#[test]
fn a_click_outside_the_results_does_nothing() {
    let mut p = launcher();
    screen(&mut p, 60, 12);
    let area = p.list_area;

    click(&mut p, area.x, area.y - 1);
    click(&mut p, area.x, area.bottom());

    assert!(sent(&mut p).is_empty());
}

#[test]
fn a_click_below_the_last_result_does_nothing() {
    let mut p = launcher();
    screen(&mut p, 60, 12);
    let area = p.list_area;

    click(&mut p, area.x, area.y + 6);

    assert!(sent(&mut p).is_empty());
}

#[test]
fn the_screen_has_the_search_line_the_results_and_what_each_says() {
    let mut p = launcher();

    let out = screen(&mut p, 60, 12);

    assert!(out.contains("❯"), "{out}");
    assert!(out.contains("Type to search"), "{out}");
    for line in ["Notes", "Firefox", "Web browser", "GIMP", "Image editor"] {
        assert!(out.contains(line), "missing {line:?} in\n{out}");
    }
    assert!(!out.contains("app-sysdeck-old-1"), "{out}");
    assert!(out.contains('╭'), "{out}");
}

#[test]
fn the_search_is_shown_instead_of_the_hint() {
    let mut p = launcher();
    type_in(&mut p, "gim");

    let out = screen(&mut p, 60, 12);

    assert!(out.contains("❯ gim"), "{out}");
    assert!(!out.contains("Type to search"), "{out}");
    assert!(!out.contains("Firefox"), "{out}");
}

#[test]
fn nothing_found_is_said() {
    let mut p = launcher();
    type_in(&mut p, "zzz");

    let out = screen(&mut p, 60, 12);

    assert!(out.contains("no matching applications"), "{out}");
}

#[test]
fn a_launcher_that_has_not_read_the_applications_yet_says_so() {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.show_compact();

    let out = screen(&mut p, 60, 12);

    assert!(out.contains("Reading"), "{out}");
}

#[test]
fn a_small_window_still_shows_the_chosen_result() {
    let mut p = launcher();
    for _ in 0..3 {
        press(&mut p, KeyCode::Down);
    }

    let out = screen(&mut p, 40, 6);

    assert!(out.contains("Inkscape"), "{out}");
}

#[test]
fn the_ordinary_panel_is_not_a_launcher() {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));

    assert!(!p.captures_text());
    assert_eq!(
        p.rows().len(),
        6,
        "running, favorite, pinned and the whole catalog"
    );
}

#[test]
fn in_the_ordinary_list_one_click_points_and_a_second_starts() {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    screen(&mut p, 115, 32);
    let line = p.row_lines[1];
    let (column, row) = (p.list_area.x + 4, p.list_area.y + line as u16);

    click(&mut p, column, row);
    assert!(sent(&mut p).is_empty(), "the first only points");
    click(&mut p, column, row);

    assert!(matches!(
        sent(&mut p).as_slice(),
        [Request::Act(Action::LaunchTransient { name, .. })] if name == "Notes"
    ));
}
