use crate::{Desktop, OutputId, Rect, WindowId, WorkspaceNumber};

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1000,
    height: 600,
};
const LAPTOP: OutputId = OutputId(0);
const TV: OutputId = OutputId(1);
const PROJECTOR: OutputId = OutputId(2);

fn number(n: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(n).unwrap()
}

/// A window on workspace 1; a television that mirrors the laptop.
fn mirrored() -> Desktop {
    let mut desktop = Desktop::default();
    desktop.open(WindowId(1)).unwrap();
    assert!(desktop.add_output(TV));
    assert!(desktop.set_mirror(TV, Some(LAPTOP)));
    desktop
}

fn windows(desktop: &Desktop, output: OutputId) -> Vec<(u64, bool)> {
    let scene = desktop.place_on(output, SCREEN, 20);
    scene
        .windows
        .iter()
        .map(|p| (p.window.0, p.focused))
        .collect()
}

#[test]
fn a_mirror_shows_what_its_screen_shows_and_follows_it() {
    let mut desktop = mirrored();
    assert_eq!(desktop.shown_on(TV), Some(number(1)));
    assert_eq!(windows(&desktop, TV), windows(&desktop, LAPTOP));
    assert_eq!(windows(&desktop, TV), [(1, true)]);

    desktop.show(number(4));
    assert_eq!(desktop.shown_on(TV), Some(number(4)));
    assert_eq!(desktop.source_of(TV), LAPTOP);
    assert_eq!(desktop.source_of(LAPTOP), LAPTOP);
}

#[test]
fn the_keyboard_never_goes_to_a_mirror() {
    let mut desktop = mirrored();
    assert!(desktop.focus_output(TV));
    assert_eq!(desktop.focused_output(), LAPTOP);

    // Nor does a workspace shown there take it: the mirror is not where it is seen.
    desktop.show(number(1));
    assert_eq!(desktop.focused_output(), LAPTOP);
    assert_eq!(desktop.output_of(WindowId(1)), Some(LAPTOP));
}

#[test]
fn making_the_focused_screen_a_mirror_moves_the_keyboard_to_the_other() {
    let mut desktop = Desktop::default();
    desktop.add_output(TV);
    desktop.focus_output(TV);
    assert!(desktop.set_mirror(TV, Some(LAPTOP)));
    assert_eq!(desktop.focused_output(), LAPTOP);
}

#[test]
fn a_mirror_can_stop_and_shows_its_own_workspace_again() {
    let mut desktop = mirrored();
    assert!(desktop.set_mirror(TV, None));
    assert_eq!(desktop.shown_on(TV), Some(number(2)));
    assert!(windows(&desktop, TV).is_empty());
}

#[test]
fn a_mirror_of_a_mirror_or_of_itself_or_of_nothing_is_refused() {
    let mut desktop = mirrored();
    desktop.add_output(PROJECTOR);
    assert!(!desktop.set_mirror(PROJECTOR, Some(TV)));
    assert!(!desktop.set_mirror(PROJECTOR, Some(PROJECTOR)));
    assert!(!desktop.set_mirror(PROJECTOR, Some(OutputId(9))));
    assert!(!desktop.set_mirror(OutputId(9), Some(LAPTOP)));
    assert_eq!(desktop.source_of(PROJECTOR), PROJECTOR);
}

#[test]
fn a_screen_that_becomes_a_mirror_frees_the_ones_that_mirrored_it() {
    let mut desktop = mirrored();
    desktop.add_output(PROJECTOR);
    assert!(desktop.set_mirror(LAPTOP, Some(PROJECTOR)));
    assert_eq!(desktop.source_of(TV), TV);
    assert_eq!(desktop.source_of(LAPTOP), PROJECTOR);
}

#[test]
fn unplugging_the_screen_that_is_mirrored_leaves_the_mirror_on_its_own() {
    let mut desktop = Desktop::default();
    desktop.add_output(TV);
    desktop.add_output(PROJECTOR);
    assert!(desktop.set_mirror(PROJECTOR, Some(TV)));
    assert!(desktop.remove_output(TV));
    assert_eq!(desktop.source_of(PROJECTOR), PROJECTOR);
}

#[test]
fn several_screens_can_mirror_the_same_one_and_one_that_stops_leaves_the_others() {
    let mut desktop = mirrored();
    desktop.add_output(PROJECTOR);
    assert!(desktop.set_mirror(PROJECTOR, Some(LAPTOP)));
    assert_eq!(desktop.source_of(TV), LAPTOP);
    assert_eq!(desktop.source_of(PROJECTOR), LAPTOP);

    assert!(desktop.set_mirror(TV, None));
    assert_eq!(desktop.source_of(TV), TV);
    assert_eq!(desktop.source_of(PROJECTOR), LAPTOP);
}
