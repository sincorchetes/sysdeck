#![allow(clippy::unwrap_used)]

use super::*;
use crate::keys::Action;
use crate::swipe::Step;
use crate::wmconf::WmConf;

fn swipes(text: &str) -> Swipes {
    WmConf::parse(text).unwrap().swipes().clone()
}

fn problem(text: &str) -> (usize, String) {
    let problems = WmConf::parse(text).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
    let first = problems.first().unwrap();
    (first.line, first.what.clone())
}

#[test]
fn a_file_that_says_nothing_of_swipes_leaves_the_ones_it_has() {
    assert_eq!(swipes(""), Swipes::default());
    assert_eq!(swipes("focus-follows-mouse on\n"), Swipes::default());
}

#[test]
fn a_gesture_gives_a_swipe_an_action_in_place_of_what_it_did() {
    let swipes = swipes("gesture 3 up scratchpad\ngesture 3 left lock\ngesture 4 down close\n");
    assert_eq!(swipes.action(3, Direction::Up), Some(Action::Scratchpad));
    assert_eq!(swipes.action(3, Direction::Left), Some(Action::Lock));
    assert_eq!(swipes.action(4, Direction::Down), Some(Action::Close));
    // What the file does not say stays as it was.
    assert_eq!(
        swipes.action(3, Direction::Right),
        Some(Action::Step(Step::Previous))
    );
}

#[test]
fn the_action_takes_its_arguments_as_a_binding_does() {
    let swipes = swipes("gesture 4 right workspace 5\ngesture 4 up focus left\n");
    let five = sysdeck_wm_tree::WorkspaceNumber::new(5).unwrap();
    assert_eq!(swipes.action(4, Direction::Right), Some(Action::Show(five)));
    assert_eq!(
        swipes.action(4, Direction::Up),
        Some(Action::Focus(Direction::Left))
    );
    assert!(WmConf::parse("gesture 3 up workspace 11\n").is_err());
}

#[test]
fn exec_in_a_gesture_is_kept_by_its_place_like_one_of_a_binding() {
    let conf = WmConf::parse("gesture 3 down exec foot --title swipe\n").unwrap();
    // The first `exec` of the file is the place 0.
    assert_eq!(
        conf.swipes().action(3, Direction::Down),
        Some(Action::Exec(0))
    );
    assert_eq!(
        conf.command(0),
        Some(&["foot", "--title", "swipe"].map(str::to_owned)[..])
    );
}

#[test]
fn the_relative_workspaces_are_actions_of_the_list() {
    let swipes = swipes("gesture 4 left next-workspace\ngesture 4 right previous-workspace\n");
    assert_eq!(
        swipes.action(4, Direction::Left),
        Some(Action::Step(Step::Next))
    );
    assert_eq!(
        swipes.action(4, Direction::Right),
        Some(Action::Step(Step::Previous))
    );
}

#[test]
fn ungesture_leaves_a_swipe_with_nothing_and_the_rest_alone() {
    let swipes = swipes("ungesture 3 left\nungesture 4 up\n");
    assert_eq!(swipes.action(3, Direction::Left), None);
    assert_eq!(
        swipes.action(3, Direction::Right),
        Some(Action::Step(Step::Previous))
    );
    // With nothing left for any way of them, three fingers go to the programs.
    let none = self::swipes("ungesture 3 left\nungesture 3 right\n");
    assert!(!none.is_ours(3));
}

#[test]
fn the_file_is_read_in_order() {
    let after = swipes("ungesture 3 left\ngesture 3 left lock\n");
    assert_eq!(after.action(3, Direction::Left), Some(Action::Lock));
    let before = swipes("gesture 3 left lock\nungesture 3 left\n");
    assert_eq!(before.action(3, Direction::Left), None);
}

#[test]
fn off_leaves_every_swipe_to_the_programs_and_a_gesture_after_it_gives_one_back() {
    let off = swipes("gesture off\n");
    assert!(!off.is_ours(3) && !off.is_ours(4));
    let back = swipes("gesture off\ngesture 4 up lock\n");
    assert!(back.is_ours(4) && !back.is_ours(3));
    // Before `off` it is as if it had not been said.
    let before = swipes("gesture 4 up lock\ngesture off\n");
    assert!(!before.is_ours(4));
}

#[test]
fn the_trigger_is_release_unless_the_file_says_threshold() {
    assert_eq!(swipes("").trigger(), Trigger::Release);
    assert_eq!(
        swipes("gesture trigger threshold\n").trigger(),
        Trigger::Threshold
    );
    assert_eq!(
        swipes("gesture trigger threshold\ngesture trigger release\n").trigger(),
        Trigger::Release
    );
}

#[test]
fn only_three_or_four_fingers_and_the_four_ways_are_understood() {
    for fingers in ["2", "5", "0", "-3", "three", "03x", "4294967299"] {
        let text = format!("gesture {fingers} left lock\n");
        let (line, what) = problem(&text);
        assert_eq!(line, 1);
        assert!(what.contains("fingers"), "{what}");
    }
    for way in ["Left", "north", "diagonal"] {
        let (_, what) = problem(&format!("gesture 3 {way} lock\n"));
        assert!(what.contains("not a way"), "{what}");
    }
    assert!(WmConf::parse("ungesture 5 left\n").is_err());
    assert!(WmConf::parse("ungesture 3 sideways\n").is_err());
}

#[test]
fn a_gesture_that_is_not_complete_or_whose_action_is_not_one_is_a_mistake_with_its_line() {
    for text in [
        "gesture\n",
        "gesture 3\n",
        "gesture 3 left\n",
        "gesture off now\n",
        "gesture trigger\n",
        "gesture trigger soon\n",
        "ungesture\n",
        "ungesture 3\n",
        "ungesture 3 left lock\n",
    ] {
        let (line, _) = problem(text);
        assert_eq!(line, 1, "{text:?}");
    }
    let (line, what) = problem("# a comment\n\ngesture 3 left reboot\n");
    assert_eq!((line, what.as_str()), (3, "reboot is not an action"));
    // `off` and `trigger` are not fingers.
    assert!(WmConf::parse("gesture off lock\n").is_err());
}

#[test]
fn each_incomplete_line_says_what_the_line_is() {
    // Fingers and way with no action: it is the form of `gesture` that is told, not an action
    // that is missing, nor a trigger that is not one.
    let (_, what) = problem("gesture 3 left\n");
    assert!(
        what.starts_with("gesture is: gesture FINGERS WAY ACTION"),
        "{what}"
    );
    let (_, what) = problem("gesture\n");
    assert!(what.starts_with("gesture is:"), "{what}");
    let (_, what) = problem("ungesture 3\n");
    assert_eq!(what, "ungesture is: ungesture FINGERS WAY");
    let (_, what) = problem("ungesture\n");
    assert_eq!(what, "ungesture is: ungesture FINGERS WAY");
    let (_, what) = problem("gesture trigger soon\n");
    assert!(what.contains("not release or threshold"), "{what}");
}

#[test]
fn one_mistake_anywhere_leaves_the_whole_file_unused() {
    let text = "gesture 3 up lock\ngesture 9 up lock\n";
    assert_eq!(WmConf::parse(text).unwrap_err().len(), 1);
}

#[test]
fn the_gestures_count_with_the_bindings_in_their_limit() {
    let mut text = String::new();
    for at in 0..=crate::wmconf::MOST_BINDINGS {
        text.push_str(&format!("gesture 3 up exec tool{at}\n"));
    }
    let problems = WmConf::parse(&text).unwrap_err();
    assert_eq!(problems.len(), 1);
    let first = problems.first().unwrap();
    assert!(first.what.contains("bindings"), "{first:?}");
}
