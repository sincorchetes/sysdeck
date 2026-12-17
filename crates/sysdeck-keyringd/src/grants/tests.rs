use super::*;

fn program(exe: &str, hash: &str) -> Program {
    Program {
        exe: exe.to_owned(),
        hash: hash.to_owned(),
    }
}

#[test]
fn what_was_said_of_a_program_is_found_by_its_path_and_its_hash_together() {
    let mut grants = Grants::default();
    assert!(grants.is_empty());
    grants
        .set(program("/bin/a", "11"), Standing::Always)
        .unwrap();
    assert_eq!(
        grants.standing(&program("/bin/a", "11")),
        Some(Standing::Always)
    );
    assert_eq!(grants.standing(&program("/bin/a", "22")), None, "replaced");
    assert_eq!(grants.standing(&program("/bin/b", "11")), None, "elsewhere");
    assert_eq!(grants.len(), 1);
    assert!(!grants.is_empty());
}

#[test]
fn saying_it_again_replaces_and_does_not_add() {
    let mut grants = Grants::default();
    grants
        .set(program("/bin/a", "11"), Standing::Always)
        .unwrap();
    grants
        .set(program("/bin/a", "11"), Standing::Never)
        .unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(
        grants.standing(&program("/bin/a", "11")),
        Some(Standing::Never)
    );
}

#[test]
fn a_program_is_forgotten_and_only_that_one() {
    let mut grants = Grants::default();
    grants
        .set(program("/bin/a", "11"), Standing::Always)
        .unwrap();
    grants
        .set(program("/bin/b", "11"), Standing::Never)
        .unwrap();
    assert!(grants.forget(&program("/bin/a", "11")));
    assert!(!grants.forget(&program("/bin/a", "11")));
    assert_eq!(grants.len(), 1);
    assert_eq!(grants.programs().next().unwrap().0.exe, "/bin/b");
}

#[test]
fn the_list_is_as_long_as_the_most_and_no_longer_but_a_known_program_still_changes() {
    let mut grants = Grants::default();
    for n in 0..MOST_PROGRAMS {
        grants
            .set(program(&format!("/bin/{n}"), "aa"), Standing::Always)
            .unwrap();
    }
    assert_eq!(
        grants.set(program("/bin/one-more", "aa"), Standing::Always),
        Err(Error::Full)
    );
    grants
        .set(program("/bin/0", "aa"), Standing::Never)
        .unwrap();
    assert_eq!(grants.len(), MOST_PROGRAMS);
}

#[test]
fn the_text_goes_out_and_comes_back_the_same() {
    let mut grants = Grants::default();
    grants
        .set(program("/bin/a b", "11"), Standing::Always)
        .unwrap();
    grants
        .set(program("/bin/\"c\"", "22"), Standing::Never)
        .unwrap();
    assert_eq!(Grants::from_text(&grants.to_text()), Ok(grants));
    assert_eq!(Grants::default().to_text(), "[]");
}

#[test]
fn what_is_not_a_list_is_refused() {
    for text in [
        "",
        "{}",
        "null",
        "[1]",
        r#"[{"exe":"/a"}]"#,
        r#"[{"exe":"/a","hash":"1","standing":"maybe"}]"#,
        r#"[{"exe":"/a","hash":"1","standing":"always"}"#,
    ] {
        assert_eq!(Grants::from_text(text), Err(Error::Unreadable), "{text:?}");
    }
}

#[test]
fn a_list_that_is_too_long_is_refused_before_it_is_read() {
    let too_many: Vec<String> = (0..=MOST_PROGRAMS)
        .map(|n| format!(r#"{{"exe":"/bin/{n}","hash":"aa","standing":"always"}}"#))
        .collect();
    let text = format!("[{}]", too_many.join(","));
    assert_eq!(Grants::from_text(&text), Err(Error::Unreadable));
    let huge = format!(
        r#"[{{"exe":"{}","hash":"","standing":"never"}}]"#,
        "a".repeat(MOST_TEXT)
    );
    assert_eq!(Grants::from_text(&huge), Err(Error::Unreadable));
}

#[test]
fn a_list_of_exactly_the_most_programs_and_the_most_bytes_is_read() {
    let line = |n: usize| format!(r#"{{"exe":"/bin/{n}","hash":"aa","standing":"always"}}"#);
    let full: Vec<String> = (0..MOST_PROGRAMS).map(line).collect();
    let text = format!("[{}]", full.join(","));
    assert_eq!(Grants::from_text(&text).unwrap().len(), MOST_PROGRAMS);
    let padded = |extra: usize| format!("[{}]{}", full.join(","), " ".repeat(extra));
    let room = MOST_TEXT - text.len();
    assert!(Grants::from_text(&padded(room)).is_ok());
    assert_eq!(Grants::from_text(&padded(room + 1)), Err(Error::Unreadable));
}

#[test]
fn a_list_with_one_program_more_than_the_most_is_refused() {
    let lines: Vec<String> = (0..=MOST_PROGRAMS)
        .map(|n| format!(r#"{{"exe":"/bin/{n}","hash":"aa","standing":"never"}}"#))
        .collect();
    let text = format!("[{}]", lines.join(","));
    assert!(text.len() < MOST_TEXT);
    assert_eq!(Grants::from_text(&text), Err(Error::Unreadable));
}

#[test]
fn a_list_that_names_a_program_twice_keeps_the_last_word() {
    let text = r#"[{"exe":"/a","hash":"1","standing":"always"},{"exe":"/a","hash":"1","standing":"never"}]"#;
    let grants = Grants::from_text(text).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants.standing(&program("/a", "1")), Some(Standing::Never));
}

#[test]
fn the_longest_list_fits_what_the_vault_holds_for_a_secret() {
    let mut grants = Grants::default();
    for n in 0..MOST_PROGRAMS {
        let exe = format!("/{}{n:04}", "x".repeat(crate::peer::MOST_PATH - 5));
        grants
            .set(program(&exe, &"f".repeat(64)), Standing::Always)
            .unwrap();
    }
    assert!(grants.to_text().len() <= MOST_TEXT);
    assert!(grants.to_text().len() <= sysdeck_vault::limits::MAX_SECRET);
}
