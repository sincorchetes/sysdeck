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

#[test]
fn the_sessions_of_a_folder_are_found_by_name_and_the_first_folder_wins() {
    let root =
        std::env::temp_dir().join(format!("sysdeck-greeter-{}-sessions", std::process::id()));
    let (first, second) = (root.join("first"), root.join("second"));
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    fs::write(first.join("zeta.desktop"), entry("Name=Zeta\nExec=zeta")).unwrap();
    fs::write(first.join("alpha.desktop"), entry("Name=alpha\nExec=a1")).unwrap();
    fs::write(first.join("notes.txt"), "not a session").unwrap();
    fs::write(second.join("alpha.desktop"), entry("Name=Other\nExec=a2")).unwrap();
    fs::write(second.join("beta.desktop"), entry("Name=Beta\nExec=b")).unwrap();
    fs::write(second.join("broken.desktop"), "no group at all").unwrap();

    let found = discover(&[first, second, root.join("missing")], "en");
    fs::remove_dir_all(&root).unwrap();

    let names: Vec<(&str, &str)> = found
        .iter()
        .map(|s| (s.name.as_str(), s.command[0].as_str()))
        .collect();
    assert_eq!(names, [("alpha", "a1"), ("Beta", "b"), ("Zeta", "zeta")]);
}

#[test]
fn a_file_longer_than_the_limit_is_read_only_up_to_it() {
    let root = std::env::temp_dir().join(format!("sysdeck-greeter-{}-long", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let padding = "# x\n".repeat(usize::try_from(MAX_FILE).unwrap());
    fs::write(
        root.join("late.desktop"),
        entry(&format!("Name=A\n{padding}Exec=late")),
    )
    .unwrap();

    let found = discover(std::slice::from_ref(&root), "en");
    fs::remove_dir_all(&root).unwrap();

    assert!(found.is_empty(), "the command came after the limit");
}

#[test]
fn the_default_folders_follow_the_data_folders_and_include_the_one_of_nixos() {
    let dirs = default_dirs();

    assert!(dirs.contains(&PathBuf::from(
        "/run/current-system/sw/share/wayland-sessions"
    )));
    assert!(
        dirs.iter()
            .all(|d| d.ends_with("wayland-sessions") && d.is_absolute())
    );
}
