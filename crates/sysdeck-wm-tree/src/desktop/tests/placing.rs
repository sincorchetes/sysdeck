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
        .place(SCREEN)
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
