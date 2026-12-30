//! A change cut short is undone only on the file it wrote (finding A-17 of the audit of
//! 2026-12-29).

use super::{
    tests::{GROUP, Tree, create},
    *,
};

/// The copies of a change cut short: the old and new text of the group file, and the file it
/// was written to.
fn cut_short(tree: &Tree, new: &str, inode: &str) {
    let state = tree.0.join(STATE);
    fs::write(state.join("group.old"), GROUP).unwrap();
    fs::write(state.join("group.new"), new).unwrap();
    fs::write(state.join("group.inode"), inode).unwrap();
}

fn inode_now(tree: &Tree) -> String {
    inode_of(&File::open(tree.0.join("etc/group")).unwrap()).unwrap()
}

#[test]
fn a_file_that_is_still_the_one_written_is_given_its_old_text() {
    let tree = Tree::new("recover-same", None);
    fs::write(tree.0.join("etc/group"), "root:x:0:\nTRUNC").unwrap();
    cut_short(&tree, &format!("{GROUP}team:x:1000:\n"), &inode_now(&tree));
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), GROUP);
    assert!(tree.kept().is_empty());
}

#[test]
fn a_file_replaced_by_another_program_since_is_left_as_it_is() {
    let tree = Tree::new("recover-replaced", None);
    cut_short(&tree, &format!("{GROUP}team:x:1000:\n"), &inode_now(&tree));
    // `useradd` writes a new file and renames it over the old one.
    let theirs = format!("{GROUP}carol:x:1002:\n");
    let beside = tree.0.join("etc/group+");
    fs::write(&beside, &theirs).unwrap();
    fs::rename(&beside, tree.0.join("etc/group")).unwrap();
    Disk::under(&tree.0).recover().unwrap();
    assert_eq!(tree.read("group"), theirs, "what useradd did is kept");
    assert!(tree.kept().is_empty(), "and the copies are forgotten");
}

#[test]
fn a_change_keeps_which_file_it_writes_before_it_writes() {
    let tree = Tree::new("recover-inode", None);
    let disk = Disk::under(&tree.0);
    let plan = disk.plan(&create("team"), true).unwrap();
    let state = tree.0.join(STATE);
    write_all(&state, &plan).unwrap();
    let kept = fs::read_to_string(state.join("group.inode")).unwrap();
    assert_eq!(kept, inode_now(&tree));
    assert!(kept.contains(':'), "{kept}");
}
