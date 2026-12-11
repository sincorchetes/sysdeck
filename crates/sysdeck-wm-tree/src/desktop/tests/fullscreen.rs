use crate::{Desktop, Direction, Rect, WindowId, WorkspaceNumber};

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1000,
    height: 600,
};
const DIALOG: Rect = Rect {
    x: 100,
    y: 100,
    width: 200,
    height: 100,
};

fn desktop(windows: u64) -> Desktop {
    let mut desktop = Desktop::default();
    for id in 1..=windows {
        desktop.open(WindowId(id)).unwrap();
    }
    desktop
}

fn seen(desktop: &Desktop) -> Vec<u64> {
    let scene = desktop.place_fullscreen(SCREEN, 20).unwrap();
    scene.windows.iter().map(|p| p.window.0).collect()
}

#[test]
fn the_focused_window_fills_the_screen_and_the_key_undoes_it() {
    let mut desktop = desktop(2);
    assert_eq!(desktop.fullscreen(), None);
    assert!(desktop.place_fullscreen(SCREEN, 20).is_none());

    desktop.toggle_fullscreen();

    let scene = desktop.place_fullscreen(SCREEN, 20).unwrap();
    assert_eq!(scene.windows.len(), 1);
    let only = *scene.windows.first().unwrap();
    assert_eq!((only.window, only.area), (WindowId(2), SCREEN));
    assert!(only.fullscreen && only.focused && !only.floating);
    assert!(scene.titles.is_empty());

    desktop.toggle_fullscreen();
    assert_eq!(desktop.fullscreen(), None);
    assert!(!desktop.wants_fullscreen(WindowId(2)));
}

#[test]
fn with_the_focus_elsewhere_the_tree_is_seen_and_coming_back_fills_again() {
    let mut desktop = desktop(2);
    desktop.toggle_fullscreen();

    desktop.focus(Direction::Left);
    assert_eq!(desktop.fullscreen(), None);
    assert!(desktop.wants_fullscreen(WindowId(2)));

    desktop.focus(Direction::Right);
    assert_eq!(desktop.fullscreen(), Some(WindowId(2)));

    // A new window takes the focus, and gives the screen back when it closes.
    desktop.open(WindowId(3)).unwrap();
    assert_eq!(desktop.fullscreen(), None);
    desktop.close(WindowId(3));
    desktop.focus_window(WindowId(2));
    assert_eq!(desktop.fullscreen(), Some(WindowId(2)));
}

#[test]
fn a_dialog_stays_over_the_window_that_fills_the_screen() {
    let mut desktop = desktop(2);
    desktop.toggle_fullscreen();
    desktop.open(WindowId(3)).unwrap();
    desktop.float(WindowId(3), DIALOG);

    assert_eq!(desktop.fullscreen(), Some(WindowId(2)));
    assert_eq!(seen(&desktop), [2, 3]);
    let scene = desktop.place_fullscreen(SCREEN, 20).unwrap();
    let focus: Vec<bool> = scene.windows.iter().map(|p| p.focused).collect();
    assert_eq!(focus, [false, true]);
    assert_eq!(scene.titles.len(), 1);
    assert_eq!(scene.titles.first().unwrap().window, WindowId(3));
}

#[test]
fn a_floating_window_can_fill_the_screen_and_is_not_seen_twice() {
    let mut desktop = desktop(1);
    desktop.float(WindowId(1), DIALOG);
    desktop.set_fullscreen(WindowId(1), true);

    assert_eq!(seen(&desktop), [1]);
    assert!(
        desktop
            .place_fullscreen(SCREEN, 20)
            .unwrap()
            .titles
            .is_empty()
    );
    assert_eq!(desktop.floating_area(WindowId(1)), Some(DIALOG));
}

#[test]
fn a_program_that_asked_before_it_floated_still_fills_the_screen() {
    let mut desktop = desktop(1);
    desktop.set_fullscreen(WindowId(1), true);
    desktop.float(WindowId(1), DIALOG);

    assert_eq!(desktop.fullscreen(), Some(WindowId(1)));
}

#[test]
fn closing_or_sending_it_away_forgets_it() {
    let mut desktop = desktop(2);
    desktop.toggle_fullscreen();
    desktop.send_to(WorkspaceNumber::new(2).unwrap());
    assert!(!desktop.wants_fullscreen(WindowId(2)));

    desktop.toggle_fullscreen();
    desktop.close(WindowId(1));
    assert!(!desktop.wants_fullscreen(WindowId(1)));
}

#[test]
fn only_the_one_that_has_it_can_give_it_up() {
    let mut desktop = desktop(2);
    desktop.set_fullscreen(WindowId(2), true);
    desktop.set_fullscreen(WindowId(1), false);
    assert_eq!(desktop.fullscreen(), Some(WindowId(2)));
    // A window that is nowhere changes nothing.
    desktop.set_fullscreen(WindowId(9), true);
    assert_eq!(desktop.fullscreen(), Some(WindowId(2)));
}
