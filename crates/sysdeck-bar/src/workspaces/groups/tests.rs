use super::*;

type Screens = Groups<u32, char, &'static str>;

fn names<'a>(groups: &'a Screens, output: &'static str) -> Vec<&'a str> {
    groups
        .of(&output)
        .map(|w| w.shown().map(|w| w.name.as_str()).collect())
        .unwrap_or_default()
}

/// Two screens, each with its own pair of workspaces, told in the order the compositor does.
fn two_screens() -> Screens {
    let mut groups = Screens::default();
    for (group, output, first) in [('a', "left", 1), ('b', "right", 3)] {
        groups.add_group(group);
        groups.set_output(&group, Some(output));
        for key in [first, first + 1] {
            groups.add_workspace(key);
            groups.name(&key, &key.to_string());
            groups.enter(&group, &key);
        }
    }
    groups
}

#[test]
fn each_screen_shows_the_workspaces_of_its_own_group() {
    let groups = two_screens();
    assert_eq!(names(&groups, "left"), ["1", "2"]);
    assert_eq!(names(&groups, "right"), ["3", "4"]);
    assert!(groups.of(&"third").is_none());
}

#[test]
fn what_is_said_before_a_workspace_enters_its_group_is_kept() {
    let mut groups = Screens::default();
    groups.add_group('a');
    groups.set_output(&'a', Some("left"));
    groups.add_workspace(1);
    groups.name(&1, "one");
    groups.state(&1, true, false);
    groups.enter(&'a', &1);
    let shown: Vec<_> = groups.of(&"left").unwrap().shown().collect();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].active);
    assert_eq!(shown[0].name, "one");
}

#[test]
fn a_state_reaches_only_the_workspace_it_is_about() {
    let mut groups = two_screens();
    groups.state(&3, true, false);
    groups.state(&4, false, true);
    let left_active = groups
        .of(&"left")
        .unwrap()
        .shown()
        .filter(|w| w.active)
        .count();
    let right: Vec<_> = groups
        .of(&"right")
        .unwrap()
        .shown()
        .map(|w| w.active)
        .collect();
    assert_eq!(left_active, 0);
    assert_eq!(right, [true]);
}

#[test]
fn a_group_for_all_screens_serves_the_ones_nobody_claimed() {
    let mut groups = Screens::default();
    groups.add_group('a');
    groups.add_workspace(1);
    groups.name(&1, "1");
    groups.enter(&'a', &1);
    assert_eq!(names(&groups, "left"), ["1"]);
    assert_eq!(names(&groups, "right"), ["1"]);
}

#[test]
fn a_group_or_a_workspace_that_goes_is_forgotten() {
    let mut groups = two_screens();
    groups.remove(&1);
    assert_eq!(names(&groups, "left"), ["2"]);
    groups.leave(&2);
    assert!(names(&groups, "left").is_empty());
    groups.remove_group(&'b');
    assert!(groups.of(&"right").is_none());
}

#[test]
fn what_comes_from_outside_is_bounded() {
    let mut groups = Screens::default();
    (0..100_u8).for_each(|n| groups.add_group(char::from(n)));
    assert_eq!(groups.groups.len(), MOST_GROUPS);
}

#[test]
fn a_group_keeps_no_more_than_the_most_there_are() {
    let mut groups = Screens::default();
    groups.add_group('a');
    for key in 0..32 {
        groups.add_workspace(key);
        groups.enter(&'a', &key);
    }
    groups.add_workspace(100);
    groups.enter(&'a', &100);
    assert_eq!(groups.of(&"nowhere").map(|w| w.shown().count()), Some(32));
}
