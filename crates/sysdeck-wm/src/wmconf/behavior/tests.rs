#![allow(clippy::unwrap_used)]

use super::super::WmConf;
use super::*;

fn behavior(text: &str) -> Behavior {
    WmConf::parse(text).unwrap().behavior().clone()
}

fn wrong(text: &str) -> String {
    WmConf::parse(text).unwrap_err().remove(0).what
}

fn number(n: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(n).unwrap()
}

#[test]
fn nothing_said_is_the_focus_on_a_click_and_no_workspace_with_a_home() {
    assert_eq!(behavior("# nothing\n"), Behavior::default());
    assert!(!Behavior::default().focus_follows_mouse);
}

#[test]
fn the_focus_follows_the_mouse_when_the_file_says_so_and_the_last_line_stands() {
    assert!(behavior("focus-follows-mouse on\n").focus_follows_mouse);
    assert!(!behavior("focus-follows-mouse on\nfocus-follows-mouse off\n").focus_follows_mouse);
}

#[test]
fn a_workspace_has_the_screen_that_is_said_and_a_later_line_changes_it() {
    let found = behavior(
        "workspace 3 output DP-1\nworkspace 4 output HDMI-A-1\nworkspace 3 output eDP-1\n",
    );
    assert_eq!(
        found.homes,
        [
            (number(4), "HDMI-A-1".to_owned()),
            (number(3), "eDP-1".to_owned())
        ]
    );
}

#[test]
fn what_is_not_a_workspace_or_a_connector_or_a_value_is_refused() {
    assert!(wrong("workspace 0 output DP-1\n").contains("1 to 10"));
    assert!(wrong("workspace 11 output DP-1\n").contains("1 to 10"));
    assert!(wrong("workspace x output DP-1\n").contains("1 to 10"));
    assert!(wrong("workspace 1 output \"DP 1\"\n").contains("connector"));
    assert!(wrong("workspace 1 output \"DP-1;ls\"\n").contains("connector"));
    assert!(wrong("workspace 1 output \"\"\n").contains("connector"));
    assert!(WmConf::parse(&format!("workspace 1 output {}\n", "a".repeat(33))).is_err());
    assert!(WmConf::parse(&format!("workspace 1 output {}\n", "a".repeat(32))).is_ok());
    assert!(wrong("workspace 1 on DP-1\n").contains("workspace N output NAME"));
    assert!(wrong("workspace 1\n").contains("workspace N output NAME"));
    assert!(wrong("focus-follows-mouse maybe\n").contains("on or off"));
    assert!(wrong("focus-follows-mouse\n").contains("one value"));
}

#[test]
fn a_line_with_a_mistake_makes_the_whole_file_unused() {
    assert!(WmConf::parse("focus-follows-mouse on\nworkspace 99 output DP-1\n").is_err());
}

#[test]
fn the_selection_of_the_middle_button_is_on_unless_the_file_says_off_and_the_last_line_stands() {
    assert!(!Behavior::default().primary_selection_off);
    assert!(!behavior("# nothing\n").primary_selection_off);
    assert!(behavior("primary-selection off\n").primary_selection_off);
    assert!(!behavior("primary-selection off\nprimary-selection on\n").primary_selection_off);
    assert!(wrong("primary-selection maybe\n").contains("on or off"));
    assert!(wrong("primary-selection\n").contains("one value"));
}
