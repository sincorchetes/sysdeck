use std::os::unix::fs::MetadataExt;

use super::*;

const PASSWD: &str = "root:x:0:0:root:/root:/bin/sh\nana:x:1000:100:Ana:/home/ana:/bin/sh\nbob:x:1001:1001:Bob:/home/bob:/bin/sh\n";
pub(super) const GROUP: &str = "root:x:0:\ndialout:x:17:ana\nusers:x:100:\nbob:x:1001:\n";

pub(super) struct Tree(pub(super) PathBuf);

impl Tree {
    pub(super) fn new(label: &str, gshadow: Option<&str>) -> Self {
        let root =
            std::env::temp_dir().join(format!("sysdeck-groupd-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::create_dir_all(root.join(STATE)).unwrap();
        fs::write(root.join("etc/passwd"), PASSWD).unwrap();
        fs::write(root.join("etc/group"), GROUP).unwrap();
        if let Some(text) = gshadow {
            fs::write(root.join("etc/gshadow"), text).unwrap();
        }
        Self(root)
    }

    pub(super) fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join("etc").join(name)).unwrap()
    }

    pub(super) fn kept(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.0.join(STATE))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn create(name: &str) -> Edit {
    Edit::Create { name: name.into() }
}

fn add(group: &str, user: &str) -> Edit {
    Edit::Add {
        group: group.into(),
        user: user.into(),
    }
}

#[test]
fn a_change_is_written_in_place_keeping_the_file_and_leaves_no_copies() {
    let tree = Tree::new("place", None);
    let before = fs::metadata(tree.0.join("etc/group")).unwrap();
    let disk = Disk::under(&tree.0);
    disk.apply(&create("team")).unwrap();
    assert_eq!(tree.read("group"), format!("{GROUP}team:x:1000:\n"));
    let after = fs::metadata(tree.0.join("etc/group")).unwrap();
    assert_eq!(
        before.ino(),
        after.ino(),
        "the same file, not a new one renamed over it"
    );
    assert_eq!(before.mode(), after.mode());
    assert!(tree.kept().is_empty(), "{:?}", tree.kept());
}

#[test]
fn a_file_that_gets_shorter_is_cut() {
    let tree = Tree::new("shorter", None);
    let disk = Disk::under(&tree.0);
    disk.apply(&add("dialout", "bob")).unwrap();
    disk.apply(&Edit::Remove {
        group: "dialout".into(),
        user: "bob".into(),
    })
    .unwrap();
    disk.apply(&Edit::Remove {
        group: "dialout".into(),
        user: "ana".into(),
    })
    .unwrap();
    assert_eq!(
        tree.read("group"),
        GROUP.replace("dialout:x:17:ana", "dialout:x:17:")
    );
}

#[test]
fn gshadow_is_kept_in_step_where_the_machine_has_one() {
    let tree = Tree::new("gshadow", Some("root:::\ndialout:!::ana\n"));
    Disk::under(&tree.0).apply(&create("team")).unwrap();
    assert_eq!(tree.read("gshadow"), "root:::\ndialout:!::ana\nteam:!::\n");
    assert_eq!(tree.read("group"), format!("{GROUP}team:x:1000:\n"));
}

#[test]
fn a_refusal_changes_nothing_and_keeps_nothing() {
    let tree = Tree::new("refused", None);
    let disk = Disk::under(&tree.0);
    for edit in [
        create("root"),
        create("dialout"),
        add("root", "ana"),
        add("dialout", "ghost"),
        Edit::Delete {
            name: "dialout".into(),
        },
    ] {
        assert!(
            matches!(disk.apply(&edit), Err(Failure::Refused(_))),
            "{edit:?}"
        );
    }
    assert_eq!(tree.read("group"), GROUP);
    assert!(tree.kept().is_empty());
}

#[test]
fn checking_writes_nothing() {
    let tree = Tree::new("check", None);
    let disk = Disk::under(&tree.0);
    assert!(disk.check(&create("team")).is_ok());
    assert!(matches!(
        disk.check(&create("root")),
        Err(Failure::Refused(Refusal::Name))
    ));
    assert_eq!(tree.read("group"), GROUP);
    assert!(tree.kept().is_empty());
}

#[test]
fn a_change_that_was_cut_short_is_undone_at_the_start() {
    let tree = Tree::new("cut", None);
    let new = format!("{GROUP}team:x:1000:\n");
    // The copies were kept, and the file was left half written: new text over old, uncut.
    fs::write(tree.0.join(STATE).join("group.old"), GROUP).unwrap();
    fs::write(tree.0.join(STATE).join("group.new"), &new).unwrap();
    fs::write(
        tree.0.join("etc/group"),
        "root:x:0:\ndialout:x:17:ana\nTRUNC",
    )
    .unwrap();
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), GROUP);
    assert!(tree.kept().is_empty());
}

#[test]
fn a_change_that_did_finish_is_kept() {
    let tree = Tree::new("finished", None);
    let new = format!("{GROUP}team:x:1000:\n");
    fs::write(tree.0.join(STATE).join("group.old"), GROUP).unwrap();
    fs::write(tree.0.join(STATE).join("group.new"), &new).unwrap();
    fs::write(tree.0.join("etc/group"), &new).unwrap();
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), new);
    assert!(tree.kept().is_empty());
}

#[test]
fn if_one_file_finished_and_the_other_did_not_both_go_back() {
    let tree = Tree::new("both", Some("root:::\n"));
    let (new_group, new_shadow) = (format!("{GROUP}team:x:1000:\n"), "root:::\nteam:!::\n");
    for (name, old, new) in [
        ("group", GROUP, new_group.as_str()),
        ("gshadow", "root:::\n", new_shadow),
    ] {
        fs::write(tree.0.join(STATE).join(format!("{name}.old")), old).unwrap();
        fs::write(tree.0.join(STATE).join(format!("{name}.new")), new).unwrap();
    }
    // The group file was written, and the machine went down before gshadow was.
    fs::write(tree.0.join("etc/group"), &new_group).unwrap();
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), GROUP);
    assert_eq!(tree.read("gshadow"), "root:::\n");
}

#[test]
fn with_nothing_to_undo_nothing_is_touched() {
    let tree = Tree::new("idle", None);
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), GROUP);
}

#[test]
fn a_link_or_a_folder_in_place_of_the_file_is_never_followed() {
    let tree = Tree::new("link", None);
    fs::remove_file(tree.0.join("etc/group")).unwrap();
    fs::write(tree.0.join("elsewhere"), GROUP).unwrap();
    std::os::unix::fs::symlink(tree.0.join("elsewhere"), tree.0.join("etc/group")).unwrap();
    let disk = Disk::under(&tree.0);
    assert!(matches!(disk.apply(&create("team")), Err(Failure::Io(_))));
    assert_eq!(fs::read_to_string(tree.0.join("elsewhere")).unwrap(), GROUP);
}

#[test]
fn a_file_that_is_too_big_is_refused_not_read_whole() {
    let tree = Tree::new("big", None);
    fs::write(
        tree.0.join("etc/group"),
        "x".repeat(MAX_BYTES as usize + 10),
    )
    .unwrap();
    assert!(matches!(
        Disk::under(&tree.0).check(&create("team")),
        Err(Failure::Io(_))
    ));
}

#[test]
fn undoing_gives_every_file_the_text_it_had_before() {
    let tree = Tree::new("undo", Some("root:::\n"));
    let (group, gshadow) = (
        open(&tree.0.join("etc/group"), true).unwrap(),
        open(&tree.0.join("etc/gshadow"), true).unwrap(),
    );
    write_in_place(&group, "half written").unwrap();
    let pending = |name, file, old: &str| Pending {
        name,
        file,
        old: old.into(),
        new: String::new(),
    };
    let plan = [
        pending("group", group, GROUP),
        pending("gshadow", gshadow, "root:::\n"),
    ];
    undo(&plan).unwrap();
    assert_eq!(tree.read("group"), GROUP);
    assert_eq!(tree.read("gshadow"), "root:::\n");
}

#[test]
fn recovering_never_follows_a_link_and_leaves_the_copies_when_it_cannot() {
    let tree = Tree::new("recover-link", None);
    fs::write(tree.0.join(STATE).join("group.old"), GROUP).unwrap();
    fs::write(tree.0.join(STATE).join("group.new"), "other").unwrap();
    fs::remove_file(tree.0.join("etc/group")).unwrap();
    fs::write(tree.0.join("elsewhere"), "untouched").unwrap();
    std::os::unix::fs::symlink(tree.0.join("elsewhere"), tree.0.join("etc/group")).unwrap();
    assert!(Disk::under(&tree.0).recover().is_err());
    assert_eq!(
        fs::read_to_string(tree.0.join("elsewhere")).unwrap(),
        "untouched"
    );
}

#[test]
fn a_copy_that_is_too_big_is_not_taken_for_a_change_to_undo() {
    let tree = Tree::new("recover-big", None);
    let huge = "x".repeat(MAX_BYTES as usize + 10);
    fs::write(tree.0.join(STATE).join("group.old"), &huge).unwrap();
    fs::write(tree.0.join(STATE).join("group.new"), &huge).unwrap();
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), GROUP, "nothing was written over it");
}

#[test]
fn the_copies_are_for_the_owner_alone_even_over_an_older_one() {
    let tree = Tree::new("modes", None);
    let state = tree.0.join(STATE);
    let old = state.join("gshadow.old");
    fs::write(&old, "x").unwrap();
    fs::set_permissions(&old, fs::Permissions::from_mode(0o644)).unwrap();
    keep(&state, "gshadow", "old", "g:$6$secret::\n").unwrap();
    assert_eq!(fs::metadata(&old).unwrap().mode() & 0o777, 0o600);
}

#[test]
fn only_the_people_of_passwd_are_known() {
    let tree = Tree::new("people", None);
    let people = Disk::under(&tree.0).people().unwrap();
    let names: Vec<_> = people
        .iter()
        .map(|p| (p.name.as_str(), p.uid, p.gid))
        .collect();
    assert_eq!(
        names,
        [("root", 0, 0), ("ana", 1000, 100), ("bob", 1001, 1001)]
    );
}
