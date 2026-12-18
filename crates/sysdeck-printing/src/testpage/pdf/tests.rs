use super::*;

fn page(lines: Vec<(&str, String)>) -> Page {
    Page {
        title: "Test".into(),
        lines: lines
            .into_iter()
            .map(|(label, value)| (label.to_owned(), value))
            .collect(),
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The shown strings of a page, as written (still escaped), one for each `Tj`.
fn shown(file: &[u8]) -> Vec<String> {
    text(file)
        .lines()
        .filter(|line| line.starts_with("BT "))
        .map(|line| {
            let start = line.find(" Td (").unwrap() + 5;
            let end = line.rfind(") Tj ET").unwrap();
            line[start..end].to_owned()
        })
        .collect()
}

/// How many characters a string has once its escapes are read.
fn length(escaped: &str) -> usize {
    let bytes = escaped.as_bytes();
    let (mut at, mut count) = (0, 0);
    while at < bytes.len() {
        at += match (bytes[at], bytes.get(at + 1)) {
            (b'\\', Some(d)) if d.is_ascii_digit() => 4,
            (b'\\', _) => 2,
            _ => 1,
        };
        count += 1;
    }
    count
}

fn offset_of(file: &[u8], needle: &str) -> usize {
    text(file).find(needle).unwrap()
}

#[test]
fn the_file_is_a_pdf_whose_table_points_at_its_objects() {
    let file = render(&page(vec![("Printer", "hp".into())]));
    let all = text(&file);
    assert!(all.starts_with("%PDF-1.4\n") && all.ends_with("%%EOF\n"));
    let start: usize = all
        .split("startxref\n")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(all[start..].starts_with("xref\n0 7\n"));
    let entries: Vec<&str> = all[start..].lines().skip(3).take(6).collect();
    for (number, entry) in entries.iter().enumerate() {
        let at: usize = entry[..10].parse().unwrap();
        assert!(
            all[at..].starts_with(&format!("{} 0 obj\n", number + 1)),
            "{entry}"
        );
        assert!(entry.ends_with(" 00000 n "));
    }
    assert!(all.contains("/Count 1") && all.contains("/Size 7"));
    assert_eq!(all.matches("/Type /Page ").count(), 1);
}

#[test]
fn the_length_of_the_stream_is_the_length_of_its_content() {
    let file = render(&page(vec![("Printer", "hp".into())]));
    let all = text(&file);
    let declared: usize = all
        .split("/Length ")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let from = offset_of(&file, "stream\n") + "stream\n".len();
    let to = offset_of(&file, "endstream");
    assert_eq!(to - from, declared);
}

#[test]
fn parentheses_and_backslashes_cannot_close_the_string() {
    let evil = ") Tj ET BT /F1 99 Tf 0 0 Td (pwned \\ ( ) \\)".to_owned();
    let file = render(&page(vec![("a(b)", evil)]));
    let strings = shown(&file);
    assert_eq!(
        strings.len(),
        2,
        "the title and one line, no more operators"
    );
    let operators = text(&file)
        .lines()
        .filter(|line| line.starts_with("BT "))
        .count();
    assert_eq!(operators, 2, "the text of the value is not an operator");
    assert!(
        strings[1].contains("\\) Tj ET BT /F1 99 Tf 0 0 Td \\(pwned"),
        "the injected operators are inside the string, escaped: {}",
        strings[1]
    );
    assert!(!text(&file).contains("pwned \\ ("), "escaped, not raw");
    assert!(strings[1].contains("a\\(b\\)"));
}

#[test]
fn what_is_not_ascii_or_latin_1_becomes_a_question_mark_and_controls_never_get_in() {
    let value = "ab\u{1b}]52;c;AA\u{7}\n\0\u{202e}\u{200b}\u{4e2d}\u{9f}é\u{a0}\u{ff}€".to_owned();
    let file = render(&page(vec![("x", value)]));
    assert!(
        file.iter().all(|b| matches!(b, b'\n' | b' '..=b'~')),
        "only printable ASCII and line feeds: Latin-1 is written as an octal escape"
    );
    let line = shown(&file).remove(1);
    assert!(line.contains("ab?]52;c;AA?"), "{line}");
    assert!(
        line.contains("\\351") && line.contains("\\240") && line.contains("\\377"),
        "{line}"
    );
    assert!(!line.contains('\u{1b}') && !line.contains('\0'));
}

#[test]
fn a_long_value_is_cut_to_ninety_characters_with_an_ellipsis() {
    let file = render(&page(vec![("v", "x".repeat(1 << 20))]));
    let line = shown(&file).remove(1);
    assert_eq!(length(&line), 1 + 2 + MAX_VALUE);
    assert!(line.ends_with("\\205"), "{line}");
    let exact = shown(&render(&page(vec![("v", "y".repeat(MAX_VALUE))]))).remove(1);
    assert_eq!(length(&exact), 1 + 2 + MAX_VALUE);
    assert!(!exact.contains("\\205"), "a value at the limit is not cut");
}

#[test]
fn there_is_one_page_with_at_most_sixty_lines_and_never_a_second_page() {
    let lines = (0..10_000).map(|n| ("n", n.to_string())).collect();
    let file = render(&page(lines));
    assert_eq!(shown(&file).len(), 1 + MAX_LINES);
    assert_eq!(text(&file).matches("/Type /Page ").count(), 1);
    assert!(text(&file).contains("/Count 1"));
}

#[test]
fn the_text_stays_inside_a_clip_of_the_margins_and_the_box_and_rulers_are_drawn() {
    let all = text(&render(&page(vec![])));
    assert!(all.contains("q 36 36 523 770 re W n\n"));
    assert!(all.contains("36 36 523 770 re S"));
    assert_eq!(all.matches(" l S\n").count(), 19 + 28);
}

#[test]
fn the_lines_go_down_the_page_from_the_first_one_by_one_line_height() {
    let file = render(&page(vec![
        ("a", "1".into()),
        ("b", "2".into()),
        ("c", "3".into()),
    ]));
    let ys: Vec<String> = text(&file)
        .lines()
        .filter(|line| line.starts_with("BT "))
        .map(|line| {
            line.split(" Td")
                .next()
                .unwrap()
                .rsplit(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(ys, ["790", "740", "728.5", "717"]);
}

#[test]
fn both_fonts_are_the_standard_ones_in_win_ansi() {
    let all = text(&render(&page(vec![])));
    assert!(all.contains(
        "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
    ));
    assert!(all.contains("/BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding"));
}

#[test]
fn the_string_function_keeps_latin_1_as_octal_and_escapes_the_three_specials() {
    assert_eq!(string("a(b)\\", 90), b"a\\(b\\)\\\\");
    assert_eq!(string("é", 90), b"\\351");
    assert_eq!(string("\u{9f}\u{2014}", 90), b"??");
    assert_eq!(string("abc", 3), b"abc");
    assert_eq!(string("abcd", 3), b"ab\\205");
    assert_eq!(string("", 3), b"");
}
