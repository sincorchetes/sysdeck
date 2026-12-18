use super::*;
use crate::testdir::comments;

const SAMPLE: &str = "# my choices\n[Default Applications]\ntext/html=firefox.desktop;\n\n[Added Associations]\ntext/html=a.desktop;b.desktop;\nimage/png=gimp.desktop;\n\n[Custom Group]\nweird=value\n[Removed Associations]\ntext/html=c.desktop;\n";

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn round_trip_keeps_everything() {
    let parsed = MimeApps::parse(SAMPLE).unwrap();
    assert_eq!(parsed.to_text(), SAMPLE);
    let odd = "no group\n  [ spaced ]  \nkey = v\r\nlonely line\n=x\n\n\n";
    assert_eq!(MimeApps::parse(odd).unwrap().to_text(), odd);
}

#[test]
fn a_missing_final_newline_is_added_and_empty_stays_empty() {
    assert_eq!(MimeApps::parse("[A]").unwrap().to_text(), "[A]\n");
    assert_eq!(MimeApps::parse("").unwrap().to_text(), "");
    assert_eq!(MimeApps::parse("\n").unwrap().to_text(), "\n");
    assert_eq!(MimeApps::default().to_text(), "");
}

#[test]
fn lists_by_section() {
    let parsed = MimeApps::parse(SAMPLE).unwrap();
    assert_eq!(
        parsed.list(Section::Default, "text/html"),
        ["firefox.desktop"]
    );
    assert_eq!(
        parsed.list(Section::Added, "text/html"),
        ["a.desktop", "b.desktop"]
    );
    assert_eq!(parsed.list(Section::Removed, "text/html"), ["c.desktop"]);
    assert!(parsed.list(Section::Default, "image/png").is_empty());
    assert!(parsed.list(Section::Added, "none/none").is_empty());
}

#[test]
fn the_first_line_of_a_key_wins_and_a_key_outside_its_group_does_not_count() {
    let text = "text/html=out.desktop;\n[Default Applications]\ntext/html=one.desktop;\ntext/html=two.desktop;\n[Added Associations]\ntext/plain=x.desktop;\n";
    let parsed = MimeApps::parse(text).unwrap();
    assert_eq!(parsed.list(Section::Default, "text/html"), ["one.desktop"]);
    assert!(parsed.list(Section::Added, "text/html").is_empty());
}

#[test]
fn set_list_rewrites_the_key_and_drops_repeats() {
    let text = "[Default Applications]\na/b=x.desktop;\n# note\na/b=y.desktop;\nc/d=z.desktop;\n";
    let mut parsed = MimeApps::parse(text).unwrap();
    parsed
        .set_list(Section::Default, "a/b", &ids(&["n.desktop", "m.desktop"]))
        .unwrap();
    assert_eq!(
        parsed.to_text(),
        "[Default Applications]\na/b=n.desktop;m.desktop;\n# note\nc/d=z.desktop;\n"
    );
}

#[test]
fn set_list_adds_to_the_end_of_its_group_before_the_next() {
    let mut parsed = MimeApps::parse(SAMPLE).unwrap();
    parsed
        .set_list(Section::Added, "text/css", &ids(&["e.desktop"]))
        .unwrap();
    let text = parsed.to_text();
    assert!(
        text.contains("image/png=gimp.desktop;\ntext/css=e.desktop;\n\n[Custom Group]"),
        "{text}"
    );
}

#[test]
fn set_list_makes_the_group_and_separates_it() {
    let mut parsed = MimeApps::parse("[Other]\nk=v").unwrap();
    parsed
        .set_list(Section::Removed, "a/b", &ids(&["x.desktop"]))
        .unwrap();
    assert_eq!(
        parsed.to_text(),
        "[Other]\nk=v\n\n[Removed Associations]\na/b=x.desktop;\n"
    );
    let mut empty = MimeApps::default();
    empty
        .set_list(Section::Default, "a/b", &ids(&["x.desktop"]))
        .unwrap();
    assert_eq!(empty.to_text(), "[Default Applications]\na/b=x.desktop;\n");
    let mut blank_end = MimeApps::parse("[Other]\n\n").unwrap();
    blank_end
        .set_list(Section::Added, "a/b", &ids(&["x.desktop"]))
        .unwrap();
    assert_eq!(
        blank_end.to_text(),
        "[Other]\n\n[Added Associations]\na/b=x.desktop;\n"
    );
}

#[test]
fn an_empty_list_removes_every_line_of_the_key() {
    let text = "[Default Applications]\na/b=x.desktop;\nc/d=y.desktop;\na/b=z.desktop;\n";
    let mut parsed = MimeApps::parse(text).unwrap();
    parsed.set_list(Section::Default, "a/b", &[]).unwrap();
    assert_eq!(parsed.to_text(), "[Default Applications]\nc/d=y.desktop;\n");
    parsed.set_list(Section::Default, "none/none", &[]).unwrap();
    assert_eq!(parsed.to_text(), "[Default Applications]\nc/d=y.desktop;\n");
}

#[test]
fn a_group_repeated_in_the_file_is_all_one_group() {
    let text =
        "[Added Associations]\na/b=x.desktop;\n[Other]\n[Added Associations]\nc/d=y.desktop;\n";
    let mut parsed = MimeApps::parse(text).unwrap();
    assert_eq!(parsed.list(Section::Added, "c/d"), ["y.desktop"]);
    parsed
        .set_list(Section::Added, "e/f", &ids(&["z.desktop"]))
        .unwrap();
    assert!(
        parsed
            .to_text()
            .ends_with("c/d=y.desktop;\ne/f=z.desktop;\n")
    );
}

#[test]
fn bounds_on_parse() {
    let line = format!("k={}\n", "a".repeat(MAX_LINE));
    assert!(matches!(MimeApps::parse(&line), Err(Error::TooBig)));
    let fits = format!("[G]\nk={}\n", "a".repeat(MAX_LINE - 2));
    assert!(MimeApps::parse(&fits).is_ok());
    assert!(matches!(MimeApps::parse("a\0b"), Err(Error::Malformed)));
    let lines = "\n".repeat(MAX_LINES + 1);
    assert!(matches!(MimeApps::parse(&lines), Err(Error::TooMany)));
    assert!(MimeApps::parse(&"\n".repeat(MAX_LINES)).is_ok());
    let entries = format!("[G]\n{}", "k=v\n".repeat(MAX_ENTRIES + 1));
    assert!(matches!(MimeApps::parse(&entries), Err(Error::TooMany)));
    let at_limit = format!("[G]\n{}", "k=v\n".repeat(MAX_ENTRIES));
    assert!(MimeApps::parse(&at_limit).is_ok());
    let huge = "a".repeat(MAX_FILE + 1);
    assert!(matches!(MimeApps::parse(&huge), Err(Error::TooBig)));
}

#[test]
fn hostile_shapes_do_not_panic() {
    let groups = "[g]\n".repeat(30_000);
    let parsed = MimeApps::parse(&groups).unwrap();
    assert!(parsed.list(Section::Default, "a/b").is_empty());
    let no_newline = "[Default Applications]\na/b=x.desktop;;;;;";
    let parsed = MimeApps::parse(no_newline).unwrap();
    assert_eq!(parsed.list(Section::Default, "a/b"), ["x.desktop"]);
    for text in [
        "[",
        "]",
        "[]",
        "=",
        "==",
        ";;;",
        "\r",
        "\r\n\r\n",
        "[a]b]",
        "\u{feff}[x]",
    ] {
        let parsed = MimeApps::parse(text).unwrap();
        let _ = parsed.to_text();
        let _ = parsed.list(Section::Added, text);
    }
}

#[test]
fn set_list_is_bounded() {
    let mut parsed = MimeApps::default();
    let many: Vec<String> = (0..=MAX_IDS).map(|n| format!("a{n}.desktop")).collect();
    assert!(matches!(
        parsed.set_list(Section::Default, "a/b", &many),
        Err(Error::TooMany)
    ));
    assert!(
        parsed
            .set_list(Section::Default, "a/b", &many[..MAX_IDS])
            .is_ok()
    );
    let at_limit = format!("[G]\n{}", "k=v\n".repeat(MAX_ENTRIES));
    let mut full = MimeApps::parse(&at_limit).unwrap();
    assert!(matches!(
        full.set_list(Section::Default, "a/b", &ids(&["x.desktop"])),
        Err(Error::TooMany)
    ));
    let long = vec!["a".repeat(250) + ".desktop"; MAX_IDS];
    assert!(matches!(
        MimeApps::default().set_list(Section::Default, "a/b", &long),
        Err(Error::TooBig)
    ));
}

#[test]
fn the_line_bound_leaves_room_for_a_new_group_and_key() {
    let room = "\n".repeat(MAX_LINES - 3);
    let mut parsed = MimeApps::parse(&room).unwrap();
    parsed
        .set_list(Section::Default, "a/b", &ids(&["x.desktop"]))
        .unwrap();
    let tight = "\n".repeat(MAX_LINES - 2);
    let mut parsed = MimeApps::parse(&tight).unwrap();
    let result = parsed.set_list(Section::Default, "a/b", &ids(&["x.desktop"]));
    assert!(matches!(result, Err(Error::TooMany)));
}

#[test]
fn the_file_bound_is_exact() {
    assert!(MimeApps::parse(&comments(MAX_FILE, MAX_LINE - 1)).is_ok());
    assert!(matches!(
        MimeApps::parse(&comments(MAX_FILE + 1, MAX_LINE - 1)),
        Err(Error::TooBig)
    ));
}

#[test]
fn the_line_bound_of_a_key_is_exact() {
    let mut ids: Vec<String> = vec!["a".repeat(256); 254];
    ids.push("a".repeat(253));
    let mut parsed = MimeApps::default();
    parsed.set_list(Section::Default, "a/b", &ids).unwrap();
    assert_eq!(parsed.to_text().lines().nth(1).unwrap().len(), MAX_LINE);
    ids[254].push('a');
    let result = MimeApps::default().set_list(Section::Default, "a/b", &ids);
    assert!(matches!(result, Err(Error::TooBig)));
}

#[test]
fn a_new_key_goes_after_the_header_of_an_empty_group() {
    let mut parsed = MimeApps::parse("[Removed Associations]\n[Other]\n").unwrap();
    parsed
        .set_list(Section::Removed, "a/b", &ids(&["x.desktop"]))
        .unwrap();
    assert_eq!(
        parsed.to_text(),
        "[Removed Associations]\na/b=x.desktop;\n[Other]\n"
    );
}

#[test]
fn a_new_key_goes_after_a_line_that_is_not_understood_in_its_group() {
    let text = "[Added Associations]\na/b=x.desktop;\nweird line\n[Other]\n";
    let mut parsed = MimeApps::parse(text).unwrap();
    parsed
        .set_list(Section::Added, "c/d", &ids(&["y.desktop"]))
        .unwrap();
    assert_eq!(
        parsed.to_text(),
        "[Added Associations]\na/b=x.desktop;\nweird line\nc/d=y.desktop;\n[Other]\n"
    );
}

#[test]
fn a_full_file_can_still_change_an_existing_key() {
    let at_limit = format!(
        "[Default Applications]\na/b=o.desktop;\n{}",
        "k=v\n".repeat(MAX_ENTRIES - 1)
    );
    let mut full = MimeApps::parse(&at_limit).unwrap();
    full.set_list(Section::Default, "a/b", &ids(&["x.desktop"]))
        .unwrap();
    assert_eq!(full.list(Section::Default, "a/b"), ["x.desktop"]);
}

#[test]
fn list_is_bounded_too() {
    let value = (0..MAX_IDS + 10)
        .map(|n| format!("a{n}.desktop"))
        .collect::<Vec<_>>()
        .join(";");
    let parsed = MimeApps::parse(&format!("[Default Applications]\na/b={value}\n")).unwrap();
    assert_eq!(parsed.list(Section::Default, "a/b").len(), MAX_IDS);
}
