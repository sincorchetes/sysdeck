use super::*;

fn always(_: &str) -> bool {
    true
}

fn entry(lines: &str) -> String {
    format!("[Desktop Entry]\n{lines}\n")
}

fn parsed(lines: &str, locale: &str) -> Option<Session> {
    parse("niri", &entry(lines), locale, &always)
}

#[test]
fn an_entry_is_a_name_a_command_and_the_desktops_it_names() {
    let session = parsed(
        "Name=sysdeck desktop\nExec=/bin/sysdeck-session --x\nDesktopNames=niri;GNOME",
        "en_US.UTF-8",
    )
    .unwrap();

    assert_eq!(session.id, "niri");
    assert_eq!(session.name, "sysdeck desktop");
    assert_eq!(session.command, ["/bin/sysdeck-session", "--x"]);
    assert_eq!(
        session.env(),
        [
            "XDG_SESSION_TYPE=wayland",
            "XDG_SESSION_DESKTOP=niri",
            "XDG_CURRENT_DESKTOP=niri:GNOME"
        ]
    );
}

#[test]
fn the_name_is_in_the_language_asked_for_when_the_entry_has_it() {
    let lines = "Name=Desktop\nName[es]=Escritorio\nName[es_ES]=Escritorio de España\nExec=x";

    assert_eq!(
        parsed(lines, "es_ES.UTF-8").unwrap().name,
        "Escritorio de España"
    );
    // Another country of the same language gets the language.
    assert_eq!(parsed(lines, "es_MX.UTF-8").unwrap().name, "Escritorio");
    assert_eq!(parsed(lines, "fr_FR").unwrap().name, "Desktop");
}

#[test]
fn a_hidden_entry_or_one_with_no_command_or_name_is_left_out() {
    assert!(parsed("Name=A\nExec=x\nHidden=true", "en").is_none());
    assert!(parsed("Name=A\nExec=x\nNoDisplay=true", "en").is_none());
    assert!(parsed("Name=A", "en").is_none());
    assert!(parsed("Exec=x", "en").is_none());
    assert!(parsed("Name=A\nExec=x\nHidden=false", "en").is_some());
}

#[test]
fn with_no_language_no_translation_is_taken() {
    assert_eq!(parsed("Name=A\nName[]=B\nExec=x", "").unwrap().name, "A");
}

#[test]
fn only_a_percent_and_a_letter_is_a_field_code_and_a_backslash_outside_quotes_is_itself() {
    let session = parsed("Name=A\nExec=run ab x %ab %f a\\b", "en").unwrap();

    assert_eq!(session.command, ["run", "ab", "x", "%ab", "a\\b"]);
}

#[test]
fn only_the_desktop_entry_group_is_read() {
    let text = "[Other]\nName=No\nExec=no\n[Desktop Entry]\nName=Yes\nExec=yes\n[Desktop Action a]\nExec=no\n";

    let session = parse("a", text, "en", &always).unwrap();

    assert_eq!(
        (session.name.as_str(), session.command),
        ("Yes", vec!["yes".to_owned()])
    );
}

#[test]
fn an_entry_whose_program_is_not_there_is_left_out() {
    let text = entry("Name=A\nExec=x\nTryExec=missing");

    assert!(parse("a", &text, "en", &|_| false).is_none());
    assert!(parse("a", &text, "en", &|program| program == "missing").is_some());
}

#[test]
fn the_name_has_no_control_characters_and_is_short() {
    let session = parsed("Name=\u{1b}[2JHi\u{7}\nExec=x", "en").unwrap();
    assert_eq!(session.name, "[2JHi");

    let session = parsed(&format!("Name={}\nExec=x", "n".repeat(200)), "en").unwrap();
    assert_eq!(session.name.len(), MAX_NAME);

    let session = parsed("Name=\u{1b}\nExec=x", "en").unwrap();
    assert_eq!(
        session.name, "niri",
        "with nothing to read the file name is used"
    );
}

#[test]
fn an_id_that_cannot_name_a_session_leaves_the_entry_out() {
    let text = entry("Name=A\nExec=x");
    for bad in ["", "two words", "a/b", "a;b", "\u{e9}"] {
        assert!(parse(bad, &text, "en", &always).is_none(), "{bad:?}");
    }
    assert!(parse("gnome-wayland", &text, "en", &always).is_some());
}

#[test]
fn desktop_names_that_are_not_plain_are_dropped() {
    let session = parsed(
        "Name=A\nExec=x\nDesktopNames=niri;bad name;a:b;;ok.x-y_z",
        "en",
    )
    .unwrap();

    assert_eq!(session.desktops, ["niri", "ok.x-y_z"]);
}

#[test]
fn the_command_is_split_the_way_the_specification_says() {
    let split = |line: &str| split_exec(line);

    assert_eq!(
        split("a b  c"),
        Some(vec!["a".into(), "b".into(), "c".into()])
    );
    assert_eq!(
        split(r#"run "my program" --flag="a b""#),
        Some(vec!["run".into(), "my program".into(), "--flag=a b".into()])
    );
    assert_eq!(
        split(r#"say "a \"quoted\" word""#),
        Some(vec!["say".into(), r#"a "quoted" word"#.into()])
    );
    assert_eq!(
        split(r#"empty "" end"#),
        Some(vec!["empty".into(), String::new(), "end".into()])
    );
    assert_eq!(
        split("run %f %U 100%%"),
        Some(vec!["run".into(), "100%".into()])
    );
}

#[test]
fn a_command_that_is_not_understood_is_none() {
    assert_eq!(split_exec(r#"open "never closed"#), None);
    assert_eq!(split_exec(""), None);
    assert_eq!(split_exec("%f"), None);
    assert_eq!(split_exec(&"a ".repeat(MAX_WORDS + 1)), None);
    assert_eq!(split_exec(&"a".repeat(MAX_WORD + 1)), None);
    assert_eq!(split_exec(r#""trailing \"#), None);
}
