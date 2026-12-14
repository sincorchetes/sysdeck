#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use super::*;

fn number(n: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(n).unwrap()
}

fn rules(text: &str) -> Rules {
    Rules::parse(text).unwrap()
}

fn problems(text: &str) -> Vec<Problem> {
    Rules::parse(text).unwrap_err()
}

#[test]
fn a_star_is_any_run_of_characters_also_none() {
    assert!(glob("steam_app_*", "steam_app_730"));
    assert!(glob("steam_app_*", "steam_app_"));
    assert!(!glob("steam_app_*", "steam_ap"));
    assert!(glob("*", ""));
    assert!(glob("*", "anything"));
    assert!(glob("a*c", "abc"));
    assert!(glob("a*c", "ac"));
    assert!(glob("a*c", "abcbc"));
    assert!(!glob("a*c", "abcb"));
    assert!(glob("*Data*", "My DataGrip window"));
    assert!(glob("a*b*c", "a--b--c"));
    assert!(!glob("a*b*c", "a--c--b"));
    assert!(glob("exact", "exact"));
    assert!(!glob("exact", "exact "));
    assert!(!glob("exact", "Exact"));
    assert!(glob("", ""));
    assert!(!glob("", "x"));
}

#[test]
fn a_pattern_made_of_stars_cannot_make_it_slow() {
    let pattern = "*a".repeat(60);
    let text = "a".repeat(2000);
    assert!(glob(&pattern, &text));
    assert!(!glob(&format!("{pattern}b"), &text));
}

#[test]
fn a_line_has_matchers_and_actions() {
    let parsed = rules("app=jetbrains-datagrip title=\"Activate License\" float workspace 3");
    let actions = parsed.actions_for("jetbrains-datagrip", "Activate License");
    assert_eq!(actions, [Action::Float, Action::Workspace(number(3))]);
    // Both matchers must fit.
    assert!(parsed.actions_for("jetbrains-datagrip", "Other").is_empty());
    assert!(parsed.actions_for("firefox", "Activate License").is_empty());
}

#[test]
fn a_rule_may_have_only_one_matcher() {
    let parsed = rules("title=*Calculator* float\napp=foot tile");
    assert_eq!(
        parsed.actions_for("anything", "Calculator"),
        [Action::Float]
    );
    assert_eq!(parsed.actions_for("foot", "x"), [Action::Tile]);
}

#[test]
fn comments_and_empty_lines_are_nothing() {
    let parsed = rules("# a comment\n\n   \n  # another\napp=x float\n");
    assert_eq!(parsed.0.len(), 1);
    assert_eq!(rules("").0.len(), 0);
}

#[test]
fn every_rule_that_fits_gives_its_actions_in_the_order_of_the_file() {
    let parsed = rules("app=a float\napp=a* workspace 2\napp=b tile\napp=a fullscreen tearing");
    assert_eq!(
        parsed.actions_for("a", ""),
        [
            Action::Float,
            Action::Workspace(number(2)),
            Action::Fullscreen,
            Action::Tearing
        ]
    );
    assert!(parsed.tears("a", ""));
    assert!(!parsed.tears("b", ""));
}

#[test]
fn a_quote_keeps_the_spaces_and_an_empty_pair_is_a_word() {
    assert_eq!(words(r#"a "b c" d"#).unwrap(), ["a", "b c", "d"]);
    assert_eq!(words(r#"title="x y"z"#).unwrap(), ["title=x yz"]);
    assert_eq!(words(r#""" a"#).unwrap(), ["", "a"]);
    assert_eq!(words("   ").unwrap(), Vec::<String>::new());
    assert!(words(r#"a "b"#).is_none());
}

#[test]
fn what_is_wrong_is_told_with_the_line() {
    let wrong =
        problems("app=a float\nfloat\napp=b\napp=c fly\napp=d workspace 11\napp=e workspace\n");
    let lines: Vec<usize> = wrong.iter().map(|p| p.line).collect();
    assert_eq!(lines, [2, 3, 4, 5, 6]);
    assert!(wrong[0].what.contains("app="));
    assert!(wrong[1].what.contains("action"));
    assert!(wrong[2].what.contains("fly"));
    assert!(wrong[3].what.contains("1 to 10"));
    assert!(wrong[4].what.contains("number"));
}

#[test]
fn a_workspace_is_a_number_of_the_ones_there_are() {
    assert_eq!(
        rules("app=a workspace 10").actions_for("a", ""),
        [Action::Workspace(number(10))]
    );
    for bad in ["0", "11", "-1", "x", "1.5", "256"] {
        assert!(
            Rules::parse(&format!("app=a workspace {bad}")).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn the_sizes_are_bounded() {
    assert!(Rules::parse(&format!("app={} float", "a".repeat(LONGEST_PATTERN))).is_ok());
    assert!(Rules::parse(&format!("app={} float", "a".repeat(LONGEST_PATTERN + 1))).is_err());
    assert!(Rules::parse("app= float").is_err());
    let long = format!("app=a float {}", "x".repeat(LONGEST_LINE));
    assert!(Rules::parse(&long).is_err());
    let many = "app=a float\n".repeat(MOST_RULES);
    assert_eq!(Rules::parse(&many).unwrap().0.len(), MOST_RULES);
    let too_many = "app=a float\n".repeat(MOST_RULES + 1);
    let wrong = Rules::parse(&too_many).unwrap_err();
    assert_eq!(wrong.len(), 1);
    assert_eq!(wrong[0].line, MOST_RULES + 1);
}

#[test]
fn what_is_told_back_of_a_word_is_cut_and_clean() {
    let wrong = problems(&format!("app=a {}\u{7}x", "w".repeat(100)));
    assert!(wrong[0].what.len() < 100);
    assert!(!wrong[0].what.contains('\u{7}'));
}

#[test]
fn a_matcher_that_is_not_app_or_title_is_not_understood() {
    assert!(Rules::parse("class=a float").is_err());
    assert!(Rules::parse("app float").is_err());
}

#[test]
fn the_most_bytes_of_the_file_is_sixty_four_kibibytes() {
    assert_eq!(MOST_BYTES, 65_536);
}

#[test]
fn a_line_of_the_longest_size_is_read_and_one_byte_more_is_not() {
    let rule = "app=a float";
    let exact = format!("{rule}{}", " ".repeat(LONGEST_LINE - rule.len()));
    assert_eq!(exact.len(), LONGEST_LINE);
    assert!(Rules::parse(&exact).is_ok());
    assert!(Rules::parse(&format!("{exact} ")).is_err());
}
