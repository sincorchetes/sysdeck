use super::*;

#[test]
fn the_names_are_split_trimmed_and_the_empty_ones_dropped() {
    assert_eq!(
        rules_from(Some(" cs2 , steam_app_* ,, *")),
        ["cs2", "steam_app_*", "*"]
    );
    assert!(rules_from(None).is_empty());
    assert!(rules_from(Some("")).is_empty());
}

#[test]
fn the_names_are_bounded() {
    let many = (0..MOST_RULES + 10)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(rules_from(Some(&many)).len(), MOST_RULES);
    let long = "a".repeat(LONGEST_RULE + 1);
    assert!(rules_from(Some(&long)).is_empty());
    assert_eq!(rules_from(Some(&"a".repeat(LONGEST_RULE))).len(), 1);
}

#[test]
fn a_name_is_the_program_or_the_start_of_it_when_it_ends_in_a_star() {
    assert!(matches("cs2", "cs2"));
    assert!(!matches("cs2", "cs2-launcher"));
    assert!(!matches("cs2", "cs"));
    assert!(matches("steam_app_*", "steam_app_730"));
    assert!(matches("steam_app_*", "steam_app_"));
    assert!(!matches("steam_app_*", "steam"));
    assert!(matches("*", "anything"));
    assert!(matches("*", ""));
}

#[test]
fn a_window_may_tear_if_it_said_so_or_is_named() {
    let rules = rules_from(Some("cs2,steam_app_*"));
    assert!(allowed(&[], true, None));
    assert!(allowed(&rules, false, Some("cs2")));
    assert!(allowed(&rules, false, Some("steam_app_730")));
    assert!(!allowed(&rules, false, Some("firefox")));
    assert!(!allowed(&rules, false, None));
    assert!(!allowed(&[], false, Some("cs2")));
}
