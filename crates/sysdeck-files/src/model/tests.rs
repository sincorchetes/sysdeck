use super::*;

fn entry(name: &str, kind: Kind, size: u64, age: u64) -> Entry {
    Entry {
        name: name.into(),
        kind,
        size,
        age: Some(Duration::from_secs(age)),
        mode: 0o644,
        exact: true,
        origin: None,
        pin: None,
    }
}

fn names(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

fn mixed() -> Vec<Entry> {
    vec![
        entry("b.txt", Kind::File, 10, 100),
        entry("Zdir", Kind::Dir, 4096, 500),
        entry("a.txt", Kind::File, 300, 900),
        entry("link", Kind::Symlink(Target::Dir), 0, 50),
        entry("adir", Kind::Dir, 4096, 10),
        entry("c.txt", Kind::File, 20, 5),
    ]
}

#[test]
fn folders_come_first_and_links_to_folders_count_as_folders() {
    for by in [Sort::Name, Sort::Size, Sort::Modified] {
        let mut list = mixed();
        sort(&mut list, by);
        let folders: Vec<bool> = list.iter().map(Entry::is_folder).collect();
        assert_eq!(folders, [true, true, true, false, false, false], "{by:?}");
    }
}

#[test]
fn by_name_it_ignores_case() {
    let mut list = mixed();
    sort(&mut list, Sort::Name);
    assert_eq!(
        names(&list),
        ["adir", "link", "Zdir", "a.txt", "b.txt", "c.txt"]
    );
}

#[test]
fn by_size_the_biggest_come_first_and_by_modified_the_newest() {
    let mut list = mixed();
    sort(&mut list, Sort::Size);
    assert_eq!(names(&list)[3..], ["a.txt", "c.txt", "b.txt"]);
    sort(&mut list, Sort::Modified);
    assert_eq!(names(&list)[3..], ["c.txt", "b.txt", "a.txt"]);
}

#[test]
fn names_that_differ_only_in_case_keep_a_stable_order() {
    let mut list = vec![
        entry("b", Kind::File, 0, 0),
        entry("B", Kind::File, 0, 0),
        entry("a", Kind::File, 0, 0),
    ];
    sort(&mut list, Sort::Name);
    assert_eq!(names(&list), ["a", "B", "b"]);
}

#[test]
fn the_sorts_cycle() {
    assert_eq!(Sort::Name.next(), Sort::Size);
    assert_eq!(Sort::Size.next(), Sort::Modified);
    assert_eq!(Sort::Modified.next(), Sort::Name);
}

#[test]
fn a_name_that_starts_with_a_dot_is_hidden() {
    assert!(entry(".bashrc", Kind::File, 0, 0).hidden());
    assert!(!entry("a.rc", Kind::File, 0, 0).hidden());
}

#[test]
fn only_folders_and_links_to_folders_can_be_entered() {
    assert!(entry("d", Kind::Dir, 0, 0).is_folder());
    assert!(entry("l", Kind::Symlink(Target::Dir), 0, 0).is_folder());
    for kind in [
        Kind::File,
        Kind::Other,
        Kind::Symlink(Target::File),
        Kind::Symlink(Target::Broken),
    ] {
        assert!(!entry("x", kind, 0, 0).is_folder(), "{kind:?}");
    }
}

#[test]
fn names_are_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}[31mb\n"), "a?[31mb?");
    assert_eq!(clean(&"n".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
}

#[test]
fn the_permission_bits_read_like_ls() {
    assert_eq!(mode_text(0o755), "rwxr-xr-x");
    assert_eq!(mode_text(0o644), "rw-r--r--");
    assert_eq!(mode_text(0o000), "---------");
    assert_eq!(
        mode_text(0o100_640),
        "rw-r-----",
        "file type bits are not permissions"
    );
}

#[test]
fn the_age_is_in_the_biggest_whole_unit() {
    for (secs, text) in [
        (0, "0s"),
        (59, "59s"),
        (60, "1m"),
        (3599, "59m"),
        (3600, "1h"),
        (86_399, "23h"),
        (86_400, "1d"),
        (604_799, "6d"),
        (604_800, "1w"),
        (2_591_999, "4w"),
        (2_592_000, "1mo"),
        (31_535_999, "12mo"),
        (31_536_000, "1y"),
        (400_000_000, "12y"),
    ] {
        assert_eq!(age_text(Duration::from_secs(secs)), text, "{secs}");
    }
}

#[test]
fn it_starts_at_home_when_that_is_a_path_and_at_the_root_otherwise() {
    let home = start_folder();
    assert!(home.is_absolute());
}
