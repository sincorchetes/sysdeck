use crate::{Desktop, OutputId, WorkspaceNumber};

const LAPTOP: OutputId = OutputId(0);
const TV: OutputId = OutputId(1);

fn number(n: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(n).unwrap()
}

/// The laptop shows workspace 1 and a television, just plugged in, shows workspace 2.
fn two_screens() -> Desktop {
    let mut desktop = Desktop::default();
    assert!(desktop.add_output(TV));
    assert_eq!(desktop.shown_on(LAPTOP), Some(number(1)));
    assert_eq!(desktop.shown_on(TV), Some(number(2)));
    desktop
}

#[test]
fn a_workspace_is_shown_on_the_screen_that_is_asked() {
    let mut desktop = two_screens();
    assert!(desktop.show_on(TV, number(7)));
    assert_eq!(desktop.shown_on(TV), Some(number(7)));
    assert_eq!(
        desktop.shown_on(LAPTOP),
        Some(number(1)),
        "the other is as it was"
    );
}

#[test]
fn a_workspace_that_another_screen_shows_is_swapped_so_that_none_is_left_with_nothing() {
    let mut desktop = two_screens();
    assert!(desktop.show_on(TV, number(1)));
    assert_eq!(desktop.shown_on(TV), Some(number(1)));
    assert_eq!(desktop.shown_on(LAPTOP), Some(number(2)));
}

#[test]
fn showing_what_the_screen_shows_already_changes_nothing() {
    let mut desktop = two_screens();
    assert!(desktop.show_on(TV, number(2)));
    assert_eq!(desktop.shown_on(TV), Some(number(2)));
    assert_eq!(desktop.shown_on(LAPTOP), Some(number(1)));
}

#[test]
fn what_is_not_a_screen_or_is_a_mirror_takes_nothing() {
    let mut desktop = two_screens();
    assert!(!desktop.show_on(OutputId(99), number(5)));
    assert!(desktop.set_mirror(TV, Some(LAPTOP)));
    assert!(
        !desktop.show_on(TV, number(5)),
        "a mirror shows what its source shows"
    );
    assert_eq!(desktop.shown_on(LAPTOP), Some(number(1)));
}
