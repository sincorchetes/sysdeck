use std::fs;

use super::*;

const LIST: &str = "# comment\ndeb [signed-by=/k.gpg] http://deb.example/debian stable main contrib # mine\n#deb http://off/ x main\ndeb-src http://deb.example/debian stable main\n";
const SOURCES: &str = "# top\nTypes: deb\nURIs: http://deb.example/debian\nSuites: stable\nComponents: main\nSigned-By:\n -----BEGIN-----\n abc\n\nTypes: deb\nURIs: https://other.example/\nSuites: ./\nEnabled: no\n";

fn changes(pairs: &[(&str, &str)]) -> Changes {
    Changes(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    )
}

#[test]
fn both_formats_say_their_repositories() {
    let lines = blocks(LIST, false);
    assert_eq!(lines.len(), 3);
    assert!(lines[0].enabled() && !lines[1].enabled());
    assert_eq!(
        value(&lines[0].section, "Options"),
        Some("[signed-by=/k.gpg]")
    );
    assert_eq!(value(&lines[0].section, "components"), Some("main contrib"));
    let stanzas = blocks(SOURCES, true);
    assert_eq!(stanzas.len(), 2);
    assert!(stanzas[0].enabled() && !stanzas[1].enabled());
    assert_eq!(
        value(&stanzas[0].section, "Signed-By"),
        Some("-----BEGIN----- abc")
    );
}

#[test]
fn a_line_keeps_its_options_and_comment() {
    let was = &blocks(LIST, false)[0].text;
    let new = rewrite(was, false, &changes(&[("Suites", "trixie")])).unwrap();
    assert_eq!(
        new,
        "deb [signed-by=/k.gpg] http://deb.example/debian trixie main contrib # mine\n"
    );
    let all = replace(LIST, false, was, Some(&new)).unwrap();
    assert_eq!(all, LIST.replace(was.as_str(), &new));
}

#[test]
fn a_stanza_changes_only_what_was_asked() {
    let was = &blocks(SOURCES, true)[0].text;
    let new = rewrite(
        was,
        true,
        &changes(&[("URIs", "https://new.example/debian"), ("Enabled", "no")]),
    )
    .unwrap();
    assert!(new.contains("URIs: https://new.example/debian\n"));
    assert!(new.contains("Signed-By:\n -----BEGIN-----\n abc\n"));
    assert!(new.ends_with("Enabled: no\n"));
}

#[test]
fn what_decides_trust_is_never_changed() {
    let was = &blocks(SOURCES, true)[0].text;
    for key in [
        "Signed-By",
        "trusted",
        "Allow-Insecure",
        "Check-Valid-Until",
        "Options",
    ] {
        let refused = rewrite(was, true, &changes(&[(key, "yes")])).unwrap_err();
        assert_eq!(refused.why, Refusal::Key, "{key}");
    }
}

#[test]
fn what_would_break_apt_is_refused() {
    let was = &blocks(LIST, false)[2].text;
    for (key, new) in [
        ("URIs", "http://plain.example/"),
        ("URIs", "https://a.example/ https://b.example/"),
        ("Types", "rpm"),
        ("Suites", ""),
        ("Suites", "a b"),
        ("Components", ""),
        ("Components", "ma;in"),
        ("Suites", "x\ndeb"),
    ] {
        assert!(
            rewrite(was, false, &changes(&[(key, new)])).is_err(),
            "{key}={new}"
        );
    }
}

#[test]
fn taking_one_away_leaves_the_rest() {
    let stanzas = blocks(SOURCES, true);
    let left = replace(SOURCES, true, &stanzas[0].text, None).unwrap();
    assert_eq!(blocks(&left, true).len(), 1);
    assert!(!left.contains("deb.example"));
    assert_eq!(
        replace(SOURCES, true, "Types: deb\n", None),
        None,
        "not as said"
    );
}

#[test]
fn only_the_files_of_apt_are_named() {
    assert_eq!(format_of("sources.list"), Some(false));
    assert_eq!(format_of("sources.list.d/a.sources"), Some(true));
    for bad in [
        "../shadow",
        "sources.list.d/../x.list",
        "sources.list.d/.a.list",
        "sources.list.d/a.conf",
        "auth.conf",
    ] {
        assert_eq!(format_of(bad), None, "{bad}");
    }
}

#[test]
fn every_file_is_looked_at_and_links_are_not() {
    let root = std::env::temp_dir().join(format!("sysdeck-apt-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("sources.list.d")).unwrap();
    fs::write(root.join("sources.list"), LIST).unwrap();
    fs::write(root.join("sources.list.d/b.sources"), SOURCES).unwrap();
    std::os::unix::fs::symlink("b.sources", root.join("sources.list.d/c.sources")).unwrap();
    let found = scan(&root);
    let _ = fs::remove_dir_all(&root);
    let files: Vec<&str> = found.iter().map(|e| e.file.as_str()).collect();
    assert_eq!(
        files,
        [
            "sources.list",
            "sources.list",
            "sources.list",
            "sources.list.d/b.sources",
            "sources.list.d/b.sources"
        ]
    );
}

#[test]
fn a_line_is_switched_off_by_commenting_it_and_on_again() {
    let was = &blocks(LIST, false)[2].text;
    let off = rewrite(was, false, &changes(&[("Enabled", "no")])).unwrap();
    assert_eq!(off, format!("# {was}"));
    assert_eq!(
        rewrite(&off, false, &changes(&[("Enabled", "yes")])).unwrap(),
        *was
    );
    assert!(blocks("# deb lines go here\n", false).is_empty());
}
