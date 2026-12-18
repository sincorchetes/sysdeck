use super::*;

#[test]
fn plain_text_is_unchanged() {
    assert_eq!(sanitize("Office printer 2", 255), "Office printer 2");
    assert_eq!(sanitize("", 10), "");
}

#[test]
fn escape_and_osc_52_become_text() {
    let hostile = "\u{1b}]52;c;aGVsbG8=\u{7}done";
    let shown = sanitize(hostile, 255);
    assert!(!shown.chars().any(char::is_control));
    assert_eq!(shown, "\u{FFFD}]52;c;aGVsbG8=\u{FFFD}done");
}

#[test]
fn every_c0_c1_and_del_is_replaced() {
    for code in (0u32..0x20).chain(0x7F..0xA0) {
        let c = char::from_u32(code).unwrap();
        assert_eq!(
            sanitize(&format!("a{c}b"), 10),
            "a\u{FFFD}b",
            "U+{code:04X}"
        );
    }
}

#[test]
fn line_separators_are_replaced() {
    assert_eq!(sanitize("a\u{2028}b\u{2029}c", 10), "a\u{FFFD}b\u{FFFD}c");
}

#[test]
fn bidi_and_zero_width_characters_are_removed() {
    for c in [
        '\u{202E}',
        '\u{200B}',
        '\u{200F}',
        '\u{2066}',
        '\u{2069}',
        '\u{FEFF}',
        '\u{00AD}',
        '\u{061C}',
        '\u{E0041}',
        '\u{2060}',
        '\u{206F}',
    ] {
        assert_eq!(sanitize(&format!("a{c}b"), 10), "ab", "U+{:04X}", c as u32);
    }
}

#[test]
fn neighbors_of_the_removed_ranges_stay() {
    for c in [
        '\u{200A}', '\u{2010}', '\u{202F}', '\u{205F}', '\u{2070}', '\u{FFFC}', '\u{00AE}',
        '\u{061B}', '\u{180D}', '\u{FFF8}',
    ] {
        assert_eq!(sanitize(&format!("a{c}b"), 10), format!("a{c}b"));
    }
}

#[test]
fn text_is_cut_with_an_ellipsis_that_fits() {
    assert_eq!(sanitize("abcdef", 4), "abc\u{2026}");
    assert_eq!(sanitize("abcd", 4), "abcd");
    assert_eq!(sanitize("abcde", 4), "abc\u{2026}");
    assert_eq!(sanitize("ab", 1), "\u{2026}");
    assert_eq!(sanitize("a", 1), "a");
    assert_eq!(sanitize("abc", 0), "");
}

#[test]
fn wide_characters_count_two_columns() {
    assert_eq!(sanitize("日本語", 6), "日本語");
    assert_eq!(sanitize("日本語", 5), "日本\u{2026}");
    assert_eq!(sanitize("日本語", 4), "日\u{2026}");
    assert_eq!(sanitize("a日", 2), "a\u{2026}");
}

#[test]
fn combining_marks_take_no_column() {
    assert_eq!(sanitize("e\u{301}e\u{301}", 2), "e\u{301}e\u{301}");
}

#[test]
fn a_huge_input_gives_a_bounded_output() {
    let raw = "x".repeat(10_000_000);
    let shown = sanitize(&raw, 80);
    assert_eq!(shown.chars().count(), 80);
    assert!(shown.ends_with('\u{2026}'));
}

#[test]
fn width_tables_cover_their_edges() {
    for c in [
        '\u{1100}',
        '\u{115F}',
        '\u{2E80}',
        '\u{A4CF}',
        '\u{AC00}',
        '\u{D7A3}',
        '\u{F900}',
        '\u{FAFF}',
        '\u{FE30}',
        '\u{FE6F}',
        '\u{FF00}',
        '\u{FF60}',
        '\u{FFE0}',
        '\u{FFE6}',
        '\u{1F300}',
        '\u{1F64F}',
        '\u{1F900}',
        '\u{1F9FF}',
        '\u{20000}',
        '\u{3FFFD}',
    ] {
        assert_eq!(width(c), 2, "U+{:04X}", c as u32);
    }
    for c in [
        '\u{300}', '\u{36F}', '\u{1AB0}', '\u{1AFF}', '\u{1DC0}', '\u{1DFF}', '\u{20D0}',
        '\u{20FF}', '\u{FE00}', '\u{FE0F}', '\u{FE20}', '\u{FE2F}',
    ] {
        assert_eq!(width(c), 0, "U+{:04X}", c as u32);
    }
    for c in [
        '\u{10FF}', '\u{1160}', '\u{2E7F}', '\u{A4D0}', '\u{ABFF}', '\u{D7A4}', '\u{F8FF}',
        '\u{FB00}', '\u{FE70}', 'a',
    ] {
        assert_eq!(width(c), 1, "U+{:04X}", c as u32);
    }
}

#[test]
fn safe_text_wraps_the_result() {
    let text = SafeText::new("a\u{1b}b", 10);
    assert_eq!(text.as_str(), "a\u{FFFD}b");
    assert_eq!(text.to_string(), "a\u{FFFD}b");
    assert!(!text.is_empty());
    assert!(SafeText::default().is_empty());
}
