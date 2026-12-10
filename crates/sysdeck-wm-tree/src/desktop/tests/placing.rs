//! Where the windows go.

use super::*;

const SCREEN: Rect = Rect {
    x: 10,
    y: 20,
    width: 101,
    height: 50,
};

/// Window, x, y, width, height and whether it has the focus.
fn placed(desktop: &Desktop) -> Vec<(u64, i32, i32, u32, u32, bool)> {
    desktop
        .place(SCREEN, 0)
        .windows
        .into_iter()
        .map(|p| {
            let a = p.area;
            (p.window.0, a.x, a.y, a.width, a.height, p.focused)
        })
        .collect()
}

#[test]
fn a_row_shares_the_width_and_covers_all_of_it() {
    assert_eq!(
        placed(&with_windows(3)),
        [
            (1, 10, 20, 34, 50, false),
            (2, 44, 20, 34, 50, false),
            (3, 78, 20, 33, 50, true),
        ]
    );
}

#[test]
fn a_column_inside_a_row_shares_its_part() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    assert_eq!(
        placed(&desktop),
        [
            (1, 10, 20, 51, 50, false),
            (2, 61, 20, 50, 25, false),
            (3, 61, 45, 50, 25, true),
        ]
    );
}

#[test]
fn only_the_chosen_tab_or_stacked_window_is_seen() {
    for layout in [Layout::Tabbed, Layout::Stacking] {
        let mut desktop = with_windows(3);
        desktop.focus_window(WindowId(2));
        desktop.set_layout(layout);
        assert_eq!(placed(&desktop), [(2, 10, 20, 101, 50, true)]);
    }
}

#[test]
fn only_one_window_has_the_focus_among_several_containers() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.focus(Direction::Left);
    let focused: Vec<bool> = placed(&desktop).iter().map(|p| p.5).collect();
    assert_eq!(focused, [true, false]);
}

#[test]
fn an_empty_workspace_places_nothing() {
    assert!(placed(&Desktop::default()).is_empty());
}

/// Window, x, y, width, height, whether it has the focus and whether it is the chosen one.
fn titles(desktop: &Desktop, bar: u32) -> Vec<(u64, i32, i32, u32, u32, bool, bool)> {
    desktop
        .place(SCREEN, bar)
        .titles
        .into_iter()
        .map(|t| {
            let a = t.area;
            (t.window.0, a.x, a.y, a.width, a.height, t.focused, t.chosen)
        })
        .collect()
}

fn bodies(desktop: &Desktop, bar: u32) -> Vec<(u64, i32, u32)> {
    desktop
        .place(SCREEN, bar)
        .windows
        .into_iter()
        .map(|p| (p.window.0, p.area.y, p.area.height))
        .collect()
}

#[test]
fn a_window_beside_others_has_its_title_above_it() {
    let desktop = with_windows(2);
    assert_eq!(
        titles(&desktop, 10),
        [
            (1, 10, 20, 51, 10, false, false),
            (2, 61, 20, 50, 10, true, true),
        ]
    );
    assert_eq!(bodies(&desktop, 10), [(1, 30, 40), (2, 30, 40)]);
}

#[test]
fn tabs_share_one_row_above_the_one_shown() {
    let mut desktop = with_windows(2);
    desktop.set_layout(Layout::Tabbed);
    assert_eq!(
        titles(&desktop, 10),
        [
            (1, 10, 20, 51, 10, false, false),
            (2, 61, 20, 50, 10, true, true),
        ]
    );
    assert_eq!(bodies(&desktop, 10), [(2, 30, 40)]);
}

#[test]
fn stacked_titles_are_one_row_each() {
    let mut desktop = with_windows(2);
    desktop.set_layout(Layout::Stacking);
    assert_eq!(
        titles(&desktop, 10),
        [
            (1, 10, 20, 101, 10, false, false),
            (2, 10, 30, 101, 10, true, true),
        ]
    );
    assert_eq!(bodies(&desktop, 10), [(2, 40, 30)]);
}

#[test]
fn a_tab_with_several_windows_is_named_after_its_focused_one() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    desktop.focus(Direction::Up);
    desktop.focus(Direction::Left);
    desktop.set_layout(Layout::Tabbed);
    let named: Vec<(u64, bool)> = titles(&desktop, 10).iter().map(|t| (t.0, t.6)).collect();
    assert_eq!(named, [(1, true), (2, false)]);

    desktop.focus(Direction::Right);
    // The tab, then the titles of the two windows of the column shown under it.
    let named: Vec<(u64, i32, bool)> = titles(&desktop, 10)
        .iter()
        .map(|t| (t.0, t.2, t.5))
        .collect();
    assert_eq!(
        named,
        [(1, 20, false), (2, 20, true), (2, 30, true), (3, 50, false)]
    );
}

#[test]
fn titles_take_no_more_than_there_is() {
    let desktop = with_windows(1);
    assert_eq!(bodies(&desktop, 80), [(1, 70, 0)]);
    assert_eq!(titles(&desktop, 80).first().map(|t| t.4), Some(50));
}
