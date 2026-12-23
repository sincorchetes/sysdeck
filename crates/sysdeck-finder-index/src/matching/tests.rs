use super::*;

use Level::{NameContains, NameExact, NamePrefix, PathContains};

fn level(path: &str, word: &str) -> Option<Level> {
    level_of(path, word)
}

#[test]
fn the_levels_are_in_the_order_of_how_good_a_find_is() {
    assert!(NameExact < NamePrefix);
    assert!(NamePrefix < NameContains);
    assert!(NameContains < PathContains);
}

#[test]
fn a_word_is_found_in_the_name_in_three_ways_and_then_in_the_folders() {
    assert_eq!(level("docs/report", "report"), Some(NameExact));
    assert_eq!(level("docs/report.txt", "report"), Some(NamePrefix));
    assert_eq!(
        level("docs/annual-report.txt", "report"),
        Some(NameContains)
    );
    assert_eq!(level("report/notes.txt", "report"), Some(PathContains));
    assert_eq!(level("docs/other.txt", "report"), None);
}

#[test]
fn a_name_is_what_follows_the_last_slash_and_a_path_without_one_is_a_name() {
    assert_eq!(level("report", "report"), Some(NameExact));
    assert_eq!(level("a/b/report", "report"), Some(NameExact));
    assert_eq!(level("report/a", "report"), Some(PathContains));
    assert_eq!(level("a/b/c", "b/c"), Some(PathContains));
}

#[test]
fn case_is_ignored_in_the_path_and_the_word_is_already_in_lower_case() {
    assert_eq!(level("Docs/REPORT", "report"), Some(NameExact));
    assert_eq!(level("Docs/Report.TXT", "report"), Some(NamePrefix));
    assert_eq!(level("Docs/Annual-REPORT", "report"), Some(NameContains));
    assert_eq!(level("DOCS/x", "docs"), Some(PathContains));
}

#[test]
fn a_word_longer_than_the_name_is_not_a_prefix_of_it() {
    assert_eq!(level("a/ab", "abc"), None);
    assert_eq!(level("ab", "abc"), None);
    assert_eq!(level("a/ab", "a/abc"), None);
}

#[test]
fn a_word_is_found_wherever_it_is_in_the_name_and_at_its_very_end() {
    assert_eq!(level("a/xxreport", "report"), Some(NameContains));
    assert_eq!(level("a/reportxx", "report"), Some(NamePrefix));
    assert_eq!(level("a/xreportx", "report"), Some(NameContains));
}

#[test]
fn text_that_is_not_ascii_is_found_with_the_lower_case_of_unicode() {
    assert_eq!(level("Fotos/ÑANDÚ.jpg", "ñandú"), Some(NamePrefix));
    assert_eq!(level("Fotos/ñandú", "ñandú"), Some(NameExact));
    assert_eq!(level("日本/語", "日本"), Some(PathContains));
    assert_eq!(level("日本/語", "語"), Some(NameExact));
    assert_eq!(level("Éclair/x", "éclair"), Some(PathContains));
    // A word of ASCII is found in a path that has more than ASCII.
    assert_eq!(level("café/report.txt", "report"), Some(NamePrefix));
    assert_eq!(level("CAFÉ/x", "café"), Some(PathContains));
}

#[test]
fn a_word_that_is_not_ascii_is_not_in_a_path_that_is() {
    assert_eq!(level("cafe/x", "café"), None);
    assert_eq!(level("a/report", "é"), None);
}

#[test]
fn a_word_is_found_the_same_way_in_a_path_that_has_more_than_ascii() {
    assert_eq!(level("docs/ábc", "docs"), Some(PathContains));
    assert_eq!(level("docs/ábc", "ábc"), Some(NameExact));
    assert_eq!(level("docs/ábcd", "ábc"), Some(NamePrefix));
}

#[test]
fn an_empty_word_is_never_asked_but_is_in_everything_if_it_is() {
    assert_eq!(level("a/b", ""), Some(NamePrefix));
    assert_eq!(level("é/b", ""), Some(NamePrefix));
    assert_eq!(level("a/", ""), Some(NameExact));
}
