use super::*;

#[test]
fn text_is_shown_line_by_line() {
    let (lines, more) = text(b"one\ntwo\r\nthree", false).unwrap();
    assert_eq!(lines, ["one", "two", "three"]);
    assert!(!more);
    assert_eq!(text(b"", false), Some((vec![], false)));
}

#[test]
fn a_file_that_has_more_than_was_read_says_so() {
    assert!(text(b"a\nb", true).unwrap().1);
}

#[test]
fn more_than_the_most_lines_is_cut_and_says_so() {
    let big = "x\n".repeat(MAX_LINES + 10);
    let (lines, more) = text(big.as_bytes(), false).unwrap();
    assert_eq!(lines.len(), MAX_LINES);
    assert!(more);
    let exact = "x\n".repeat(MAX_LINES);
    assert!(!text(exact.as_bytes(), false).unwrap().1);
}

#[test]
fn a_nul_byte_or_bytes_that_are_not_utf8_mean_it_is_not_text() {
    assert_eq!(text(b"abc\0def", false), None);
    assert_eq!(text(b"abc\xffdef", false), None);
    assert_eq!(text(&[0x7f, b'E', b'L', b'F', 0, 1], false), None);
}

#[test]
fn a_character_cut_at_the_end_of_what_was_read_is_not_a_reason() {
    let mut bytes = "caf\u{e9}".as_bytes().to_vec();
    bytes.pop();
    let (lines, _) = text(&bytes, true).unwrap();
    assert_eq!(lines, ["caf"]);
}

#[test]
fn tabs_become_spaces_and_control_characters_never_reach_the_screen() {
    let (lines, _) = text("a\tb\u{1b}]0;title\u{7}c\u{8}d".as_bytes(), false).unwrap();
    assert_eq!(lines, ["a    b\u{fffd}]0;title\u{fffd}c\u{fffd}d"]);
    assert!(!lines[0].chars().any(|c| c.is_control()));
}

#[test]
fn a_long_line_is_cut() {
    let (lines, _) = text("y".repeat(MAX_WIDTH * 3).as_bytes(), false).unwrap();
    assert_eq!(lines[0].chars().count(), MAX_WIDTH);
}
