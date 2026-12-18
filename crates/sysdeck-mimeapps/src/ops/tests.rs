use super::*;

fn parse(text: &str) -> MimeApps {
    MimeApps::parse(text).unwrap()
}

#[test]
fn set_default_puts_it_first_and_keeps_the_rest() {
    let apps = parse("[Default Applications]\na/b=old.desktop;x.desktop;\n");
    let out = set_default(&apps, "a/b", "x.desktop").unwrap();
    assert_eq!(
        out.list(Section::Default, "a/b"),
        ["x.desktop", "old.desktop"]
    );
    assert_eq!(
        apps.list(Section::Default, "a/b"),
        ["old.desktop", "x.desktop"]
    );
}

#[test]
fn set_default_on_an_empty_file_and_out_of_removed() {
    let out = set_default(&MimeApps::default(), "a/b", "x.desktop").unwrap();
    assert_eq!(out.to_text(), "[Default Applications]\na/b=x.desktop;\n");
    let apps = parse("[Removed Associations]\na/b=x.desktop;y.desktop;\n");
    let out = set_default(&apps, "a/b", "x.desktop").unwrap();
    assert_eq!(out.list(Section::Removed, "a/b"), ["y.desktop"]);
    assert_eq!(out.list(Section::Default, "a/b"), ["x.desktop"]);
}

#[test]
fn set_default_keeps_at_most_the_bound() {
    let full: Vec<String> = (0..MAX_IDS).map(|n| format!("a{n}.desktop")).collect();
    let apps = parse(&format!("[Default Applications]\na/b={}\n", full.join(";")));
    let out = set_default(&apps, "a/b", "new.desktop").unwrap();
    let list = out.list(Section::Default, "a/b");
    assert_eq!(list.len(), MAX_IDS);
    assert_eq!(list[0], "new.desktop");
}

#[test]
fn unset_default_drops_the_key_only() {
    let apps = parse(
        "[Default Applications]\na/b=x.desktop;\nc/d=y.desktop;\n[Added Associations]\na/b=z.desktop;\n",
    );
    let out = unset_default(&apps, "a/b").unwrap();
    assert_eq!(
        out.to_text(),
        "[Default Applications]\nc/d=y.desktop;\n[Added Associations]\na/b=z.desktop;\n"
    );
}

#[test]
fn add_association_appends_once_and_clears_removed() {
    let apps =
        parse("[Added Associations]\na/b=x.desktop;\n[Removed Associations]\na/b=y.desktop;\n");
    let out = add_association(&apps, "a/b", "y.desktop").unwrap();
    assert_eq!(out.list(Section::Added, "a/b"), ["x.desktop", "y.desktop"]);
    assert!(out.list(Section::Removed, "a/b").is_empty());
    let again = add_association(&out, "a/b", "y.desktop").unwrap();
    assert_eq!(again, out);
}

#[test]
fn remove_association_moves_it_to_removed_and_out_of_added_and_default() {
    let apps = parse(
        "[Default Applications]\na/b=x.desktop;z.desktop;\n[Added Associations]\na/b=x.desktop;w.desktop;\n",
    );
    let out = remove_association(&apps, "a/b", "x.desktop").unwrap();
    assert_eq!(out.list(Section::Default, "a/b"), ["z.desktop"]);
    assert_eq!(out.list(Section::Added, "a/b"), ["w.desktop"]);
    assert_eq!(out.list(Section::Removed, "a/b"), ["x.desktop"]);
    let again = remove_association(&out, "a/b", "x.desktop").unwrap();
    assert_eq!(again, out);
}

#[test]
fn untouched_files_are_not_rewritten() {
    let text = "# keep\n[Other]\nk=v\n";
    let apps = parse(text);
    let out = remove_association(&apps, "a/b", "x.desktop").unwrap();
    assert!(out.to_text().starts_with(text));
    assert_eq!(forget_nothing(&apps), apps);
}

fn forget_nothing(apps: &MimeApps) -> MimeApps {
    let mut out = apps.clone();
    forget(&mut out, Section::Default, "a/b", "x.desktop").unwrap();
    out
}

#[test]
fn invalid_names_are_refused_and_never_reach_the_file() {
    let apps = MimeApps::default();
    for mime in ["", "text", "a/b;c", "a/b\nc", "a/b=c"] {
        assert!(matches!(
            set_default(&apps, mime, "x.desktop"),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(unset_default(&apps, mime), Err(Error::Invalid(_))));
    }
    for id in [
        "",
        "x",
        "x.desktop;y.desktop",
        "x\n[Evil].desktop",
        "../x.desktop",
    ] {
        assert!(
            matches!(set_default(&apps, "a/b", id), Err(Error::Invalid(_))),
            "{id:?}"
        );
        assert!(matches!(
            add_association(&apps, "a/b", id),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            remove_association(&apps, "a/b", id),
            Err(Error::Invalid(_))
        ));
    }
}
