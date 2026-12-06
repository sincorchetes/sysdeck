use std::{fs, path::PathBuf};

use super::*;

static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn tree(passwd: &str, group: &str) -> PathBuf {
    let at = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("sysdeck-users-etc-{}-{at}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("etc")).unwrap();
    fs::write(root.join("etc/passwd"), passwd).unwrap();
    fs::write(root.join("etc/group"), group).unwrap();
    root
}

#[test]
fn the_groups_and_their_members_are_read() {
    let root = tree("", "root:x:0:\nwheel:x:10:ana,bob\nusers:x:100:\n");
    let found = groups(&root);
    assert_eq!(found.len(), 3);
    assert_eq!(found[1].name, "wheel");
    assert_eq!(found[1].gid, 10);
    assert_eq!(found[1].members, ["ana", "bob"]);
    assert!(found[2].members.is_empty());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_main_group_of_each_user_is_read() {
    let root = tree(
        "root:x:0:0:root:/root:/bin/sh\nana:x:1000:100:Ana:/home/ana:/bin/zsh\n",
        "",
    );
    assert_eq!(
        main_groups(&root),
        [("root".to_owned(), 0), ("ana".to_owned(), 100)]
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_line_that_is_not_of_the_shape_of_its_file_is_left_out() {
    let found =
        parse_groups("ok:x:5:\nnogid:x:abc:\nshort:x\n:x:7:\nbad name:x:8:\n\nctl\x01:x:9:\n");
    let names: Vec<_> = found.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["ok"]);
}

#[test]
fn members_and_groups_are_bounded() {
    let members = (0..MAX_MEMBERS * 2)
        .map(|i| format!("u{i}"))
        .collect::<Vec<_>>();
    let line = format!("big:x:5:{}\n", members.join(","));
    assert_eq!(parse_groups(&line)[0].members.len(), MAX_MEMBERS);
    let many: String = (0..MAX_GROUPS + 50)
        .map(|i| format!("g{i}:x:{i}:\n"))
        .collect();
    assert_eq!(parse_groups(&many).len(), MAX_GROUPS);
}

#[test]
fn a_missing_file_or_a_folder_is_nothing_not_an_error() {
    let root = std::env::temp_dir().join(format!("sysdeck-users-none-{}", std::process::id()));
    assert!(groups(&root).is_empty() && main_groups(&root).is_empty());
    let _ = fs::create_dir_all(root.join("etc/group"));
    assert!(groups(&root).is_empty(), "a folder is never read");
    let _ = fs::remove_dir_all(root);
}
