use super::*;

const READ: Action = Action::Read;
const WRITE: Action = Action::Write;

fn program(exe: &str, hash: &str) -> Program {
    Program {
        exe: exe.to_owned(),
        hash: hash.to_owned(),
    }
}

#[test]
fn what_was_said_of_a_program_is_found_by_its_path_its_hash_and_the_action_together() {
    let mut grants = Grants::default();
    assert!(grants.is_empty());
    grants
        .set(program("/bin/a", "11"), READ, Standing::Always)
        .unwrap();
    assert_eq!(
        grants.standing(&program("/bin/a", "11"), READ),
        Some(Standing::Always)
    );
    assert_eq!(
        grants.standing(&program("/bin/a", "11"), WRITE),
        None,
        "not written"
    );
    assert_eq!(
        grants.standing(&program("/bin/a", "22"), READ),
        None,
        "replaced"
    );
    assert_eq!(
        grants.standing(&program("/bin/b", "11"), READ),
        None,
        "elsewhere"
    );
    assert_eq!(grants.len(), 1);
    assert!(!grants.is_empty());
}

#[test]
fn the_two_actions_are_kept_apart_for_one_program() {
    let mut grants = Grants::default();
    let a = program("/bin/a", "11");
    grants.set(a.clone(), READ, Standing::Always).unwrap();
    grants.set(a.clone(), WRITE, Standing::Never).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants.standing(&a, READ), Some(Standing::Always));
    assert_eq!(grants.standing(&a, WRITE), Some(Standing::Never));
    assert_eq!(
        grants.programs().next().unwrap().1,
        Standings {
            read: Some(Standing::Always),
            write: Some(Standing::Never)
        }
    );
}

#[test]
fn saying_it_again_replaces_that_action_and_does_not_add() {
    let mut grants = Grants::default();
    let a = program("/bin/a", "11");
    grants.set(a.clone(), WRITE, Standing::Always).unwrap();
    grants.set(a.clone(), WRITE, Standing::Never).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants.standing(&a, WRITE), Some(Standing::Never));
    assert_eq!(grants.standing(&a, READ), None);
}

#[test]
fn a_program_is_forgotten_for_both_actions_and_only_that_one() {
    let mut grants = Grants::default();
    grants
        .set(program("/bin/a", "11"), READ, Standing::Always)
        .unwrap();
    grants
        .set(program("/bin/a", "11"), WRITE, Standing::Always)
        .unwrap();
    grants
        .set(program("/bin/b", "11"), READ, Standing::Never)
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
            .set(program(&format!("/bin/{n}"), "aa"), READ, Standing::Always)
            .unwrap();
    }
    assert_eq!(
        grants.set(program("/bin/one-more", "aa"), READ, Standing::Always),
        Err(Error::Full)
    );
    grants
        .set(program("/bin/0", "aa"), WRITE, Standing::Never)
        .unwrap();
    assert_eq!(grants.len(), MOST_PROGRAMS);
}

/// Every update of a program is another hash at the same path: the list keeps the one the user
/// answered for last, and never fills up with versions that are gone.
#[test]
fn an_answer_for_a_new_version_forgets_the_earlier_versions_at_that_path_only() {
    let mut grants = Grants::default();
    grants
        .set(program("/bin/b", "11"), READ, Standing::Always)
        .unwrap();
    for version in 0..=MOST_PROGRAMS {
        let forgotten = grants
            .set(
                program("/bin/a", &version.to_string()),
                READ,
                Standing::Always,
            )
            .unwrap();
        assert_eq!(forgotten, usize::from(version > 0), "{version}");
    }
    assert_eq!(grants.len(), 2);
    let newest = program("/bin/a", &MOST_PROGRAMS.to_string());
    assert_eq!(grants.standing(&newest, READ), Some(Standing::Always));
    assert_eq!(grants.standing(&program("/bin/a", "0"), READ), None);
    assert_eq!(
        grants.standing(&program("/bin/b", "11"), READ),
        Some(Standing::Always),
        "another path stays"
    );
}

#[test]
fn the_other_action_of_the_same_version_stays_and_that_of_an_earlier_one_goes() {
    let mut grants = Grants::default();
    let old = program("/bin/a", "11");
    let new = program("/bin/a", "22");
    grants.set(old.clone(), WRITE, Standing::Never).unwrap();
    grants.set(new.clone(), READ, Standing::Always).unwrap();
    assert_eq!(grants.set(new.clone(), WRITE, Standing::Never), Ok(0));
    assert_eq!(grants.standing(&new, READ), Some(Standing::Always));
    assert_eq!(
        grants.standing(&old, WRITE),
        None,
        "asked again if it comes back"
    );
}

#[test]
fn a_list_read_back_keeps_every_version_it_had() {
    let text =
        r#"[{"exe":"/a","hash":"1","read":"never"},{"exe":"/a","hash":"2","read":"always"}]"#;
    let grants = Grants::from_text(text).unwrap();
    assert_eq!(grants.len(), 2);
    assert_eq!(
        grants.standing(&program("/a", "1"), READ),
        Some(Standing::Never)
    );
}

#[test]
fn the_text_goes_out_and_comes_back_the_same() {
    let mut grants = Grants::default();
    grants
        .set(program("/bin/a b", "11"), READ, Standing::Always)
        .unwrap();
    grants
        .set(program("/bin/a b", "11"), WRITE, Standing::Never)
        .unwrap();
    grants
        .set(program("/bin/\"c\"", "22"), WRITE, Standing::Always)
        .unwrap();
    assert_eq!(Grants::from_text(&grants.to_text()), Ok(grants));
    assert_eq!(Grants::default().to_text(), "[]");
}

#[test]
fn an_old_always_is_for_reading_only_and_an_old_never_is_for_both() {
    let text = r#"[{"exe":"/a","hash":"1","standing":"always"},{"exe":"/b","hash":"2","standing":"never"}]"#;
    let grants = Grants::from_text(text).unwrap();
    assert_eq!(
        grants.standing(&program("/a", "1"), READ),
        Some(Standing::Always)
    );
    assert_eq!(grants.standing(&program("/a", "1"), WRITE), None);
    assert_eq!(
        grants.standing(&program("/b", "2"), READ),
        Some(Standing::Never)
    );
    assert_eq!(
        grants.standing(&program("/b", "2"), WRITE),
        Some(Standing::Never)
    );
    // Written again, the list says each action and no longer the old word.
    let again = grants.to_text();
    assert!(!again.contains("standing"), "{again}");
    assert_eq!(Grants::from_text(&again), Ok(grants));
}

#[test]
fn what_an_action_says_wins_over_the_old_word_of_the_same_line() {
    let text = r#"[{"exe":"/a","hash":"1","standing":"never","read":"always"}]"#;
    let grants = Grants::from_text(text).unwrap();
    assert_eq!(
        grants.standing(&program("/a", "1"), READ),
        Some(Standing::Always)
    );
    assert_eq!(
        grants.standing(&program("/a", "1"), WRITE),
        Some(Standing::Never)
    );
}

#[test]
fn what_is_not_a_list_is_refused() {
    for text in [
        "",
        "{}",
        "null",
        "[1]",
        r#"[{"exe":"/a"}]"#,
        r#"[{"exe":"/a","hash":"1"}]"#,
        r#"[{"exe":"/a","hash":"1","standing":"maybe"}]"#,
        r#"[{"exe":"/a","hash":"1","write":"perhaps"}]"#,
        r#"[{"exe":"/a","hash":"1","standing":"always"}"#,
    ] {
        assert_eq!(Grants::from_text(text), Err(Error::Unreadable), "{text:?}");
    }
}

#[test]
fn a_list_that_is_too_long_is_refused_before_it_is_read() {
    let too_many: Vec<String> = (0..=MOST_PROGRAMS)
        .map(|n| format!(r#"{{"exe":"/bin/{n}","hash":"aa","read":"always"}}"#))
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
    let line = |n: usize| format!(r#"{{"exe":"/bin/{n}","hash":"aa","write":"always"}}"#);
    let full: Vec<String> = (0..MOST_PROGRAMS).map(line).collect();
    let text = format!("[{}]", full.join(","));
    assert_eq!(Grants::from_text(&text).unwrap().len(), MOST_PROGRAMS);
    let padded = |extra: usize| format!("[{}]{}", full.join(","), " ".repeat(extra));
    let room = MOST_TEXT - text.len();
    assert!(Grants::from_text(&padded(room)).is_ok());
    assert_eq!(Grants::from_text(&padded(room + 1)), Err(Error::Unreadable));
}

#[test]
fn a_list_that_names_a_program_twice_keeps_the_last_word_for_each_action() {
    let text = r#"[{"exe":"/a","hash":"1","read":"always","write":"always"},{"exe":"/a","hash":"1","write":"never"}]"#;
    let grants = Grants::from_text(text).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(
        grants.standing(&program("/a", "1"), READ),
        Some(Standing::Always)
    );
    assert_eq!(
        grants.standing(&program("/a", "1"), WRITE),
        Some(Standing::Never)
    );
}

#[test]
fn the_longest_list_fits_what_the_vault_holds_for_a_secret() {
    let mut grants = Grants::default();
    for n in 0..MOST_PROGRAMS {
        let exe = format!("/{}{n:04}", "x".repeat(crate::peer::MOST_PATH - 5));
        let longest = program(&exe, &"f".repeat(64));
        grants.set(longest.clone(), READ, Standing::Always).unwrap();
        grants.set(longest, WRITE, Standing::Always).unwrap();
    }
    assert!(grants.to_text().len() <= MOST_TEXT);
    assert!(grants.to_text().len() <= sysdeck_vault::limits::MAX_SECRET);
}
