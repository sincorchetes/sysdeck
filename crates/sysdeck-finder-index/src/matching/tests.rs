#![allow(clippy::unwrap_used)]

use super::*;

use Level::{NameContains, NameExact, NamePrefix, PathContains};

/// How `word` is found in `path`: a question of that one word.
fn level(path: &str, word: &str) -> Option<Level> {
    level_of_all(path, &Query::parse(word).unwrap())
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
    let contains = IGNORING_ASCII_CASE.contains;
    assert!(contains("abc", ""));
    assert!(contains("", ""));
    assert!((AS_IT_IS.contains)("abc", ""));
}

#[test]
fn the_search_for_a_word_in_ascii_does_not_stop_at_a_first_byte_that_is_not_the_start() {
    let contains = IGNORING_ASCII_CASE.contains;
    assert!(contains("aab", "ab"));
    assert!(contains("abab", "bab"));
    assert!(contains("xxabc", "abc"));
    assert!(contains("abcxx", "abc"));
    assert!(contains("abc", "abc"));
    assert!(contains("ABC", "abc"));
    assert!(contains("xAbCx", "abc"));
    assert!(contains("aaab", "aab"));
    assert!(!contains("aaa", "aab"));
    assert!(!contains("ab", "abc"));
    assert!(!contains("", "a"));
    assert!(!contains("abd", "abc"));
    assert!(!contains("a b", "ab"));
    // The last bytes are looked at: a word that ends where the text does.
    assert!(contains("xxab", "ab"));
    assert!(!contains("xxa", "ab"));
}

#[test]
fn the_equal_and_the_start_ignore_the_case_of_ascii_and_nothing_else() {
    let ops = IGNORING_ASCII_CASE;
    assert!((ops.equals)("ReadMe", "readme"));
    assert!(!(ops.equals)("ReadMe", "readm"));
    assert!(!(ops.equals)("ReadM", "readme"));
    assert!((ops.starts)("ReadMe.TXT", "readme"));
    assert!((ops.starts)("readme", "readme"));
    assert!(!(ops.starts)("readm", "readme"));
    assert!(!(ops.starts)("xreadme", "readme"));
    assert!((ops.starts)("anything", ""));
}
