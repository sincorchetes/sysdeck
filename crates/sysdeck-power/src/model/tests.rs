use super::*;

#[test]
fn the_profiles_go_from_the_most_power_to_the_least_and_the_unknown_last() {
    let mut names = vec!["power-saver", "weird", "performance", "balanced"];
    names.sort_by_key(|n| order(n));
    assert_eq!(names, ["performance", "balanced", "power-saver", "weird"]);
}

#[test]
fn a_text_from_the_bus_loses_its_control_characters_and_is_bounded() {
    assert_eq!(clean("a\u{1b}[2Jb\n"), "a?[2Jb?");
    assert_eq!(clean(&"x".repeat(500)).chars().count(), MAX_TEXT);
}
