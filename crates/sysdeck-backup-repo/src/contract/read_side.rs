//! The cases of the contract about what a snapshot says of its entries: which names a pattern leaves
//! out, what the record of an entry says, and what is written when a file is read whole.

use super::*;
use crate::NodeId;

/// A pattern that starts with `/` is the root of the source and nothing below it: `/tmp` leaves out
/// the `tmp` of the root, not the `tmp` that a tree of data has inside. Without it, it is any name.
pub(super) fn anchored_excludes<H: Harness>(h: &mut H) {
    let root = h.root();
    h.put(&[
        ("tmp/a", b"a"),
        ("data/tmp/b", b"b"),
        ("var/cache/c", b"c"),
        ("data/var/cache/d", b"d"),
        ("x.swp", b"x"),
        ("data/y.swp", b"y"),
    ]);
    let wanted = ["/tmp", "/var/cache", "*.swp"]
        .iter()
        .fold(spec(&root), |s, p| {
            s.exclude(Pattern::new(p).unwrap()).unwrap()
        });
    let info = h.repo().backup(&wanted).unwrap();
    let mut seen = Vec::new();
    let mut folders = vec![root.in_snapshot()];
    while let Some(dir) = folders.pop() {
        for entry in h.repo().list_dir(&info.id, &dir).unwrap().entries {
            let path = dir.join(&entry.name).unwrap();
            if entry.kind == EntryKind::Folder {
                folders.push(path);
            } else {
                seen.push(path.as_str().to_owned());
            }
        }
    }
    seen.sort();
    let prefix = root.in_snapshot();
    let relative: Vec<&str> = seen
        .iter()
        .map(|p| {
            p.strip_prefix(prefix.as_str())
                .unwrap_or(p)
                .trim_start_matches('/')
        })
        .collect();
    assert_eq!(relative, ["data/tmp/b", "data/var/cache/d"]);
}

/// A writer that fails at the first byte, and one that keeps what it is given.
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("full"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the record of an entry says is what the listing says, and a file is read whole only if it is
/// the file that was confirmed.
pub(super) fn node_and_copy<H: Harness>(h: &mut H) {
    let root = h.root();
    let big: Vec<u8> = (0..(MAX_READ_BYTES * 5 / 2))
        .map(|n| (n % 251) as u8)
        .collect();
    h.put(&[("a.txt", b"hello"), ("sub/b.txt", b"bee"), ("big", &big)]);
    let id = h.repo().backup(&spec(&root)).unwrap().id;
    let top = root.in_snapshot();
    let listed = h.repo().list_dir(&id, &top).unwrap();
    let entry = |name: &str| {
        listed
            .entries
            .iter()
            .find(|e| e.name == name)
            .unwrap()
            .clone()
    };

    let file = top.join("a.txt").unwrap();
    let said = h.repo().node(&id, &file).unwrap();
    assert_eq!((said.kind, said.size, said.xattrs), (EntryKind::File, 5, 0));
    assert_eq!(
        said.id,
        entry("a.txt").node,
        "the record and the listing say the same id"
    );
    assert_eq!(said.mode & 0o7000, 0, "a plain file has no special bit");
    assert!(said.link.is_none() && said.mtime.is_some());
    let folder = h.repo().node(&id, &top.join("sub").unwrap()).unwrap();
    assert_eq!(
        (folder.kind, folder.size, folder.link),
        (EntryKind::Folder, 0, None)
    );
    assert_eq!(
        h.repo().node(&id, &TreePath::root()).unwrap().kind,
        EntryKind::Folder
    );
    assert_eq!(
        h.repo().node(&id, &top.join("missing").unwrap()),
        Err(RepoError::NotFound)
    );

    let content = said.id.clone().unwrap();
    let mut out = Vec::new();
    assert_eq!(h.repo().copy_file(&id, &file, &content, 5, &mut out), Ok(5));
    assert_eq!(out, b"hello");
    let whole = entry("big");
    let mut out = Vec::new();
    let copied = h.repo().copy_file(
        &id,
        &top.join("big").unwrap(),
        &whole.node.unwrap(),
        whole.size,
        &mut out,
    );
    assert_eq!(
        copied,
        Ok(big.len() as u64),
        "a file of more than two pieces"
    );
    assert!(out == big, "and it is the same bytes");

    // What was confirmed is not what is there: nothing is written.
    let other = NodeId::new(&"0".repeat(64)).unwrap();
    for (confirmed, size) in [(&content, 4), (&content, 6), (&other, 5)] {
        let mut out = Vec::new();
        assert_eq!(
            h.repo().copy_file(&id, &file, confirmed, size, &mut out),
            Err(RepoError::Changed)
        );
        assert!(
            out.is_empty(),
            "nothing is written for what was not confirmed"
        );
    }
    let mut out = Vec::new();
    assert_eq!(
        h.repo()
            .copy_file(&id, &top.join("sub").unwrap(), &content, 0, &mut out),
        Err(RepoError::NotFound)
    );
    assert_eq!(
        h.repo().copy_file(&id, &file, &content, 5, &mut Broken),
        Err(RepoError::Io)
    );
}

/// `list_nodes` says what `list_dir` and `node` say, entry by entry, in the same order.
pub(super) fn nodes_listing<H: Harness>(h: &mut H) {
    let root = h.root();
    h.put(&[("a.txt", b"one"), ("b/c.txt", b"two"), ("z", b"")]);
    let id = h.repo().backup(&spec(&root)).unwrap().id;
    let top = root.in_snapshot();
    let listed = h.repo().list_dir(&id, &top).unwrap();
    let nodes = h.repo().list_nodes(&id, &top).unwrap();
    assert_eq!(
        (nodes.truncated, nodes.hidden_names),
        (listed.truncated, listed.hidden_names)
    );
    let names: Vec<&str> = nodes.entries.iter().map(|(n, _)| n.as_str()).collect();
    let wanted: Vec<&str> = listed.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, wanted);
    for (name, info) in &nodes.entries {
        let alone = h.repo().node(&id, &top.join(name).unwrap()).unwrap();
        assert_eq!(*info, alone, "{name}: the record is the same read alone");
        let entry = listed.entries.iter().find(|e| &e.name == name).unwrap();
        assert_eq!(
            entry.node, info.id,
            "{name}: the listing and the record say the same id"
        );
    }
    assert_eq!(
        h.repo().list_nodes(&id, &top.join("missing").unwrap()),
        Err(RepoError::NotFound)
    );
    assert_eq!(
        h.repo().list_nodes(&id, &top.join("a.txt").unwrap()),
        Err(RepoError::NotFound)
    );
}
