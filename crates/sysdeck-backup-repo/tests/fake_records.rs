//! What a hostile repository can say in a record, as the fake is told to say it: the repository
//! hands it over exactly and nothing is cleaned, because what to do with it is for the writer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_repo::{
    BackupSpec, EntryKind, FakeRepository, Password, Record, RepoError, Repository, SourceRoot,
    TreePath,
};

fn world(records: &[(&str, Record)]) -> (FakeRepository, sysdeck_backup_repo::SnapshotId) {
    let mut repo = FakeRepository::init(&Password::new("pw".into()).unwrap());
    let root = SourceRoot::new("/work/data").unwrap();
    repo.seed_records(&root, records);
    let spec = BackupSpec::new(root).stored_as(SourceRoot::new("/").unwrap());
    let id = repo.backup(&spec).unwrap().id;
    (repo, id)
}

fn at(text: &str) -> TreePath {
    TreePath::new(text).unwrap()
}

#[test]
fn a_record_is_handed_over_as_it_is_with_its_setuid_its_owner_and_its_link() {
    let (repo, id) = world(&[
        ("suid", Record::file(b"x").mode(0o4755)),
        ("sgid-dir", Record::folder().mode(0o2755).owner(0, 0)),
        ("mine", Record::file(b"y").owner(1000, 100).xattrs(3)),
        ("abs", Record::symlink("/etc/shadow")),
        ("out", Record::symlink("../../../etc/passwd")),
        ("dev", Record::special().mode(0o666)),
        ("weird", Record::file(b"z").mode(0o170_777)),
    ]);
    let node = |p: &str| repo.node(&id, &at(p)).unwrap();
    assert_eq!(
        (node("suid").kind, node("suid").mode),
        (EntryKind::File, 0o4755)
    );
    assert_eq!(
        (node("sgid-dir").kind, node("sgid-dir").mode),
        (EntryKind::Folder, 0o2755)
    );
    let mine = node("mine");
    assert_eq!((mine.uid, mine.gid, mine.xattrs), (1000, 100, 3));
    assert_eq!(node("abs").link.as_deref(), Some("/etc/shadow"));
    assert_eq!(node("out").link.as_deref(), Some("../../../etc/passwd"));
    assert_eq!(
        (node("abs").kind, node("abs").size, node("abs").id),
        (EntryKind::Symlink, 0, None)
    );
    assert_eq!(node("dev").kind, EntryKind::Special);
    assert_eq!(
        node("weird").mode,
        0o777,
        "only the permission and the three special bits are kept"
    );
}

#[test]
fn names_that_are_not_plain_are_hidden_and_counted_and_cannot_be_asked_for() {
    let (repo, id) = world(&[
        ("ok", Record::file(b"a")),
        ("../up", Record::file(b"b")),
        ("a\nb", Record::file(b"c")),
        ("x/../y", Record::file(b"d")),
    ]);
    let top = repo.list_dir(&id, &TreePath::root()).unwrap();
    let names: Vec<&str> = top.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["ok", "x"]);
    assert_eq!(top.hidden_names, 2, "`..` and the name with a line break");
    assert!(TreePath::new("../up").is_err() && TreePath::new("a/../b").is_err());
}

#[test]
fn only_a_regular_file_is_read_whole_and_what_is_not_there_is_not_found() {
    let (repo, id) = world(&[
        ("f", Record::file(b"abc")),
        ("l", Record::symlink("f")),
        ("d", Record::folder()),
    ]);
    let content = repo.node(&id, &at("f")).unwrap().id.unwrap();
    let mut out = Vec::new();
    assert_eq!(repo.copy_file(&id, &at("f"), &content, 3, &mut out), Ok(3));
    for link_or_folder in ["l", "d", "nothing"] {
        assert_eq!(
            repo.copy_file(&id, &at(link_or_folder), &content, 3, &mut Vec::new()),
            Err(RepoError::NotFound),
            "{link_or_folder}"
        );
    }
    assert_eq!(
        repo.read_file_at(&id, &at("l"), 0, 10),
        Err(RepoError::NotFound)
    );
    assert!(repo.node(&id, &at("l")).unwrap().id.is_none());
}

#[test]
fn a_record_that_says_no_more_has_the_mode_of_what_it_is() {
    let (repo, id) = world(&[
        ("f", Record::file(b"x")),
        ("d", Record::folder()),
        ("l", Record::symlink("f")),
        ("s", Record::special()),
    ]);
    let mode = |p: &str| repo.node(&id, &at(p)).unwrap().mode;
    assert_eq!(
        (mode("f"), mode("d"), mode("l"), mode("s")),
        (0o644, 0o755, 0o777, 0o666)
    );
    let kinds = |p: &str| repo.node(&id, &at(p)).unwrap().kind;
    assert_eq!(
        (kinds("d"), kinds("l"), kinds("s")),
        (EntryKind::Folder, EntryKind::Symlink, EntryKind::Special)
    );
}

#[test]
fn the_listing_with_records_says_what_the_listing_says_of_names_and_of_the_cut() {
    let (repo, id) = world(&[
        ("ok", Record::file(b"a")),
        ("../up", Record::file(b"b")),
        ("a\nb", Record::file(b"c")),
    ]);
    let nodes = repo.list_nodes(&id, &TreePath::root()).unwrap();
    let names: Vec<&str> = nodes.entries.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        (names, nodes.hidden_names, nodes.truncated),
        (vec!["ok"], 2, false)
    );
}

#[test]
fn a_folder_with_more_than_the_limit_is_cut_and_says_so_in_both_listings() {
    let names: Vec<String> = (0..5_001).map(|n| format!("f{n:05}")).collect();
    let records: Vec<(&str, Record)> = names
        .iter()
        .map(|n| (n.as_str(), Record::file(b"x")))
        .collect();
    let (repo, id) = world(&records);
    let listed = repo.list_dir(&id, &TreePath::root()).unwrap();
    let nodes = repo.list_nodes(&id, &TreePath::root()).unwrap();
    assert_eq!((listed.entries.len(), listed.truncated), (5_000, true));
    assert_eq!((nodes.entries.len(), nodes.truncated), (5_000, true));
}

#[test]
fn a_repository_that_lets_every_name_through_does_not_hide_the_bad_ones() {
    let mut repo = FakeRepository::init(&Password::new("pw".into()).unwrap());
    let root = SourceRoot::new("/work/data").unwrap();
    repo.seed_records(
        &root,
        &[("ok", Record::file(b"a")), ("a\nb", Record::file(b"c"))],
    );
    let spec = BackupSpec::new(root).stored_as(SourceRoot::new("/").unwrap());
    let id = repo.backup(&spec).unwrap().id;
    assert_eq!(
        repo.list_dir(&id, &TreePath::root()).unwrap().hidden_names,
        1
    );
    repo.let_every_name_through();
    let listed = repo.list_dir(&id, &TreePath::root()).unwrap();
    assert_eq!((listed.entries.len(), listed.hidden_names), (2, 0));
    assert_eq!(
        repo.list_nodes(&id, &TreePath::root())
            .unwrap()
            .entries
            .len(),
        2
    );
}

#[test]
fn the_id_of_a_folder_changes_with_what_is_below_it_and_with_nothing_else() {
    let root_id = |records: &[(&str, Record)]| {
        let (repo, id) = world(records);
        let top = repo.node(&id, &TreePath::root()).unwrap().id.unwrap();
        let sub = repo.node(&id, &at("sub")).unwrap().id.unwrap();
        (top, sub)
    };
    let base = root_id(&[("sub/a", Record::file(b"1")), ("other", Record::file(b"x"))]);
    let same = root_id(&[("sub/a", Record::file(b"1")), ("other", Record::file(b"x"))]);
    let below = root_id(&[("sub/a", Record::file(b"2")), ("other", Record::file(b"x"))]);
    let outside = root_id(&[("sub/a", Record::file(b"1")), ("other", Record::file(b"y"))]);
    assert_eq!(base, same, "the same tree has the same id");
    assert_ne!(base.0, below.0, "the top changes with what is below it");
    assert_ne!(base.1, below.1, "and so does the folder");
    assert_ne!(
        base.0, outside.0,
        "the top changes with what is beside the folder"
    );
    assert_eq!(base.1, outside.1, "the folder does not");
}
