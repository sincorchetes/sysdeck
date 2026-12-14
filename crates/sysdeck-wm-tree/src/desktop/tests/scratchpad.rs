use super::*;

const AREA: Rect = Rect {
    x: 100,
    y: 100,
    width: 600,
    height: 400,
};

fn floating_ids(desktop: &Desktop) -> Vec<u64> {
    desktop
        .shown()
        .unwrap()
        .floating
        .iter()
        .map(|f| f.window.0)
        .collect()
}

#[test]
fn a_window_put_away_is_in_no_workspace() {
    let mut desktop = with_windows(2);
    assert_eq!(desktop.to_scratchpad(), Some(WindowId(2)));
    assert_eq!(tree(&desktop), "H[1*]");
    assert!(desktop.is_put_away(WindowId(2)));
    assert_eq!(desktop.focused(), Some(WindowId(1)));
}

#[test]
fn nothing_is_put_away_without_a_window() {
    let mut desktop = Desktop::default();
    assert_eq!(desktop.to_scratchpad(), None);
    assert_eq!(desktop.scratchpad(AREA), None);
}

#[test]
fn the_scratchpad_brings_it_back_floating_with_the_focus() {
    let mut desktop = with_windows(2);
    desktop.to_scratchpad();
    assert_eq!(
        desktop.scratchpad(AREA),
        Some(Scratched::Shown(WindowId(2)))
    );
    assert_eq!(floating_ids(&desktop), [2]);
    assert_eq!(desktop.focused(), Some(WindowId(2)));
    assert!(!desktop.is_put_away(WindowId(2)));
}

#[test]
fn asking_again_with_its_focus_puts_it_away() {
    let mut desktop = with_windows(2);
    desktop.to_scratchpad();
    desktop.scratchpad(AREA);
    assert_eq!(
        desktop.scratchpad(AREA),
        Some(Scratched::Hidden(WindowId(2)))
    );
    assert!(floating_ids(&desktop).is_empty());
    assert_eq!(desktop.focused(), Some(WindowId(1)));
}

#[test]
fn it_comes_back_where_it_floated() {
    let mut desktop = with_windows(2);
    desktop.float(
        WindowId(2),
        Rect {
            x: 5,
            y: 6,
            width: 300,
            height: 200,
        },
    );
    desktop.to_scratchpad();
    desktop.scratchpad(AREA);
    assert_eq!(
        desktop.floating_area(WindowId(2)),
        Some(Rect {
            x: 5,
            y: 6,
            width: 300,
            height: 200
        })
    );
}

#[test]
fn it_comes_to_the_workspace_that_is_shown() {
    let mut desktop = with_windows(2);
    desktop.to_scratchpad();
    desktop.show(number(3));
    desktop.scratchpad(AREA);
    assert_eq!(floating_ids(&desktop), [2]);
    desktop.show(number(1));
    assert!(floating_ids(&desktop).is_empty());
}

#[test]
fn the_ones_put_away_come_one_at_a_time_in_order() {
    let mut desktop = with_windows(3);
    desktop.to_scratchpad();
    desktop.to_scratchpad();
    assert_eq!(
        desktop.scratchpad(AREA),
        Some(Scratched::Shown(WindowId(3)))
    );
    // The one in front has the focus: asking puts it away instead of bringing the other.
    assert_eq!(
        desktop.scratchpad(AREA),
        Some(Scratched::Hidden(WindowId(3)))
    );
    assert_eq!(
        desktop.scratchpad(AREA),
        Some(Scratched::Shown(WindowId(3)))
    );
}

#[test]
fn a_window_that_is_put_away_counts_as_open_and_closes() {
    let mut desktop = with_windows(1);
    desktop.to_scratchpad();
    assert_eq!(desktop.open(WindowId(1)), Err(Refused::AlreadyOpen));
    assert!(desktop.close(WindowId(1)));
    assert!(!desktop.is_scratch(WindowId(1)));
    assert!(desktop.open(WindowId(1)).is_ok());
}

#[test]
fn windows_put_away_count_towards_the_most() {
    let mut desktop = Desktop::default();
    for id in 0..MAX_WINDOWS as u64 {
        desktop.open(WindowId(id)).unwrap();
        desktop.to_scratchpad();
    }
    assert_eq!(desktop.open(WindowId(9999)), Err(Refused::TooManyWindows));
}

#[test]
fn marks_find_a_window_in_any_workspace() {
    let mut desktop = with_windows(2);
    assert!(desktop.mark_focused('a'));
    desktop.show(number(4));
    assert!(desktop.jump_to_mark('a'));
    assert_eq!(desktop.current(), number(1));
    assert_eq!(desktop.focused(), Some(WindowId(2)));
    assert_eq!(desktop.marks_of(WindowId(2)), ['a']);
}

#[test]
fn a_mark_nobody_has_goes_nowhere() {
    let mut desktop = with_windows(1);
    assert!(!desktop.jump_to_mark('z'));
    assert!(!desktop.mark_focused('-'));
    desktop.mark_focused('a');
    desktop.close(WindowId(1));
    assert!(!desktop.jump_to_mark('a'));
}

#[test]
fn a_window_put_away_cannot_be_jumped_to() {
    let mut desktop = with_windows(2);
    desktop.mark_focused('a');
    desktop.to_scratchpad();
    assert!(!desktop.jump_to_mark('a'));
}
