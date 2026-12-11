use crate::{Desktop, MAX_OUTPUTS, OutputId, Rect, WindowId, WorkspaceNumber};

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1000,
    height: 600,
};
const LAPTOP: OutputId = OutputId(0);
const TV: OutputId = OutputId(1);

fn number(n: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(n).unwrap()
}

/// A window on workspace 1, and a television plugged in.
fn desktop() -> Desktop {
    let mut desktop = Desktop::default();
    desktop.open(WindowId(1)).unwrap();
    assert!(desktop.add_output(TV));
    desktop
}

fn seen(desktop: &Desktop, output: OutputId) -> Vec<(u64, bool)> {
    let scene = desktop.place_on(output, SCREEN, 20);
    scene
        .windows
        .iter()
        .map(|p| (p.window.0, p.focused))
        .collect()
}

#[test]
fn a_new_screen_shows_an_empty_workspace_and_the_keyboard_stays() {
    let desktop = desktop();
    assert_eq!(desktop.focused_output(), LAPTOP);
    assert_eq!(desktop.shown_on(LAPTOP), Some(number(1)));
    assert_eq!(desktop.shown_on(TV), Some(number(2)));
    assert_eq!(seen(&desktop, LAPTOP), [(1, true)]);
    assert!(seen(&desktop, TV).is_empty());
}

#[test]
fn a_workspace_with_windows_is_passed_over_for_an_empty_one() {
    let mut desktop = Desktop::default();
    desktop.show(number(2));
    desktop.open(WindowId(1)).unwrap();
    desktop.show(number(1));
    desktop.add_output(TV);
    assert_eq!(desktop.shown_on(TV), Some(number(3)));
}

#[test]
fn showing_a_workspace_goes_to_the_screen_that_has_it() {
    let mut desktop = desktop();
    desktop.show(number(2));
    assert_eq!(desktop.focused_output(), TV);
    assert_eq!(desktop.shown_on(LAPTOP), Some(number(1)));

    desktop.show(number(5));
    assert_eq!(desktop.shown_on(TV), Some(number(5)));
    assert_eq!(desktop.current(), number(5));

    desktop.show(number(1));
    assert_eq!(desktop.focused_output(), LAPTOP);
}

#[test]
fn only_the_screen_with_the_keyboard_has_a_focused_window() {
    let mut desktop = desktop();
    assert!(desktop.focus_output(TV));
    desktop.open(WindowId(2)).unwrap();
    assert_eq!(seen(&desktop, TV), [(2, true)]);
    assert_eq!(seen(&desktop, LAPTOP), [(1, false)]);
    assert_eq!(desktop.output_of(WindowId(1)), Some(LAPTOP));
    assert_eq!(desktop.output_of(WindowId(2)), Some(TV));

    assert!(desktop.focus_window(WindowId(1)));
    assert_eq!(desktop.focused_output(), LAPTOP);
    assert!(!desktop.focus_output(OutputId(7)));
    assert_eq!(desktop.focused_output(), LAPTOP);
}

#[test]
fn a_floating_window_of_another_screen_is_not_focused() {
    let mut desktop = desktop();
    desktop.float(WindowId(1), SCREEN);
    desktop.focus_output(TV);
    assert_eq!(seen(&desktop, LAPTOP), [(1, false)]);
}

#[test]
fn a_window_is_sent_to_the_other_screen() {
    let mut desktop = desktop();
    desktop.send_to_output(TV);
    assert_eq!(desktop.output_of(WindowId(1)), Some(TV));
    assert_eq!(desktop.focused_output(), LAPTOP);
    desktop.send_to_output(OutputId(7));
}

#[test]
fn unplugging_a_screen_keeps_its_windows() {
    let mut desktop = desktop();
    desktop.focus_output(TV);
    desktop.open(WindowId(2)).unwrap();

    assert!(desktop.remove_output(TV));

    assert_eq!(desktop.focused_output(), LAPTOP);
    assert_eq!(desktop.output_of(WindowId(2)), None);
    assert!(desktop.is_occupied(number(2)));
    desktop.show(number(2));
    assert_eq!(seen(&desktop, LAPTOP), [(2, true)]);
}

#[test]
fn the_keyboard_stays_where_it_was_when_another_screen_leaves() {
    let mut desktop = desktop();
    desktop.focus_output(TV);
    assert!(desktop.remove_output(LAPTOP));
    assert_eq!(desktop.focused_output(), TV);
    assert!(!desktop.remove_output(TV), "the last one stays");
    assert!(!desktop.remove_output(LAPTOP), "it is gone");
}

#[test]
fn of_several_screens_the_one_with_the_keyboard_keeps_it() {
    let mut desktop = desktop();
    desktop.add_output(OutputId(2));
    desktop.focus_output(OutputId(2));
    assert!(desktop.remove_output(LAPTOP));
    assert_eq!(desktop.focused_output(), OutputId(2));
}

#[test]
fn screens_are_known_once_and_there_is_a_limit() {
    let mut desktop = desktop();
    assert!(!desktop.add_output(TV));
    for n in 2..MAX_OUTPUTS {
        assert!(desktop.add_output(OutputId(n as u32)), "{n}");
    }
    assert!(!desktop.add_output(OutputId(99)));
}

#[test]
fn the_screen_a_desktop_starts_with_takes_the_name_of_the_first_monitor() {
    let mut desktop = Desktop::default();
    desktop.rename_output(LAPTOP, OutputId(5));
    assert_eq!(desktop.focused_output(), OutputId(5));
    desktop.add_output(TV);
    desktop.rename_output(TV, OutputId(5));
    assert_eq!(desktop.shown_on(TV), Some(number(2)), "taken names stay");
}

#[test]
fn a_window_fills_its_own_screen_whichever_has_the_keyboard() {
    let mut desktop = desktop();
    desktop.toggle_fullscreen();
    desktop.focus_output(TV);
    assert_eq!(desktop.fullscreen_on(LAPTOP), Some(WindowId(1)));
    assert_eq!(desktop.fullscreen_on(TV), None);
    let scene = desktop.place_fullscreen_on(LAPTOP, SCREEN, 20).unwrap();
    assert!(!scene.windows.first().unwrap().focused);
    assert!(desktop.place_fullscreen(SCREEN, 20).is_none());
}
