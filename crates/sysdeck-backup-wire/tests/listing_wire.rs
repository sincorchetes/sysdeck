//! The lists of the class: what is escaped, what is bounded, and what a cut list says.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use sysdeck_backup_wire::{
    Asked, Kind, MAX_ENTRIES, MAX_NAME, MAX_SNAPSHOTS, Progress, RestoreCounts, RestoreFailure,
    RestoreRequest, Restorer, SNAPSHOTS, SnapshotRow, Snapshots, Tree, TreeRequest, TreeRow,
    decode_snapshots, decode_text, decode_tree, encode_snapshots, encode_text, encode_tree,
    serve_restore,
};

fn tree_row(name: &str) -> TreeRow {
    TreeRow {
        kind: Kind::File,
        size: 7,
        id: Some("c".repeat(64)),
        name: name.to_owned(),
    }
}

fn snap_row(n: u64) -> SnapshotRow {
    SnapshotRow {
        id: format!("{n:064x}"),
        time: 1_800_000_000 + i64::try_from(n).unwrap(),
        host: "a host".to_owned(),
        path: "/home".to_owned(),
        paths: 1,
    }
}

#[test]
fn a_text_goes_in_a_field_in_one_way_and_comes_back_as_it_was() {
    for text in [
        "plain.txt",
        "with space",
        "a=b",
        "line\nbreak",
        "100%",
        "ñandú",
        "tab\t",
        "a/b",
    ] {
        let field = encode_text(text, false);
        assert!(!field.contains([' ', '=', '\n', '/']), "{field}");
        assert_eq!(decode_text(&field, false, MAX_NAME).unwrap(), text);
    }
    assert_eq!(
        encode_text("/a b/c", true),
        "/a%20b/c",
        "a path keeps its slashes"
    );
    assert_eq!(decode_text("/a%20b/c", true, MAX_NAME).unwrap(), "/a b/c");
}

#[test]
fn only_the_one_way_of_writing_a_text_is_read() {
    for bad in [
        "%2", "%", "%zz", "%2g", "a%", "%e9", "%C3", "%41", "%2f", "%20%2", "%FF",
    ] {
        assert!(decode_text(bad, false, MAX_NAME).is_err(), "{bad}");
    }
    assert!(
        decode_text("%2F", false, MAX_NAME).is_ok(),
        "a slash that is not a separator is written"
    );
    assert!(
        decode_text("%2F", true, MAX_NAME).is_err(),
        "and in a path it is written plain"
    );
    assert!(decode_text(&"a".repeat(MAX_NAME + 1), false, MAX_NAME).is_err());
    assert!(decode_text(&"a".repeat(MAX_NAME), false, MAX_NAME).is_ok());
}

#[test]
fn a_list_of_snapshots_reads_back_and_says_when_it_is_cut() {
    let list = Snapshots {
        rows: vec![snap_row(2), snap_row(1)],
        truncated: false,
    };
    let text = encode_snapshots(&Ok(list.clone()));
    assert!(
        text.starts_with("OK count=2 truncated=0\nSNAP id="),
        "{text}"
    );
    assert_eq!(decode_snapshots(&text).unwrap(), Ok(list));
    let cut = Snapshots {
        rows: vec![snap_row(1)],
        truncated: true,
    };
    assert_eq!(
        decode_snapshots(&encode_snapshots(&Ok(cut.clone()))).unwrap(),
        Ok(cut)
    );
    let empty = Snapshots::default();
    assert_eq!(
        decode_snapshots(&encode_snapshots(&Ok(empty.clone()))).unwrap(),
        Ok(empty)
    );
}

#[test]
fn a_list_of_entries_keeps_what_the_volume_called_them_and_counts_what_was_hidden() {
    let list = Tree {
        rows: vec![
            tree_row("a name with = and spaces"),
            TreeRow {
                kind: Kind::Folder,
                size: 0,
                id: Some("d".repeat(64)),
                name: "sub\nfolder".to_owned(),
            },
            TreeRow {
                kind: Kind::Link,
                size: 0,
                id: None,
                name: "l".to_owned(),
            },
            TreeRow {
                kind: Kind::Special,
                size: 0,
                id: None,
                name: "fifo".to_owned(),
            },
        ],
        truncated: true,
        hidden: 3,
    };
    let text = encode_tree(&Ok(list.clone()));
    assert!(
        text.starts_with("OK count=4 truncated=1 hidden=3\n"),
        "{text}"
    );
    assert_eq!(
        text.matches('\n').count(),
        5,
        "a name with a line break does not make a row of two lines"
    );
    assert_eq!(decode_tree(&text).unwrap(), Ok(list));
}

#[test]
fn a_failure_is_one_word_and_a_reply_that_is_not_what_it_said_is_refused() {
    for why in [
        RestoreFailure::Refused,
        RestoreFailure::Missing,
        RestoreFailure::Busy,
        RestoreFailure::Failed,
    ] {
        let text = encode_tree(&Err(why));
        assert_eq!(decode_tree(&text).unwrap(), Err(why));
        assert_eq!(
            decode_snapshots(&encode_snapshots(&Err(why))).unwrap(),
            Err(why)
        );
    }
    let good = encode_tree(&Ok(Tree {
        rows: vec![tree_row("x"), tree_row("y")],
        ..Tree::default()
    }));
    let head = good.lines().next().unwrap();
    let one = good.lines().nth(1).unwrap();
    for bad in [
        format!("{head}\n{one}\n"),
        format!("{head}\n{one}\n{one}\n{one}\n"),
        format!("{good}extra\n"),
        good.trim_end().to_owned(),
        good.replace("count=2", "count=5001"),
        good.replace("ENT kind=f", "ENT kind=x"),
        good.replace("name=x", "name=%zz"),
        "OK count=1\n".to_owned(),
        "ERR nothing\n".to_owned(),
        "ERR busy\nmore\n".to_owned(),
    ] {
        assert!(decode_tree(&bad).is_err(), "{bad:?}");
    }
    let many = format!("OK count={} truncated=0 hidden=0\n", MAX_ENTRIES + 1);
    assert!(
        decode_tree(&many).is_err(),
        "more rows than a list may have"
    );
    assert!(decode_snapshots(&format!("OK count={} truncated=0\n", MAX_SNAPSHOTS + 1)).is_err());
}

#[test]
fn a_request_for_a_list_has_one_reading() {
    assert_eq!(Asked::decode(SNAPSHOTS).unwrap(), Asked::Snapshots);
    let tree = TreeRequest {
        snapshot: "a".repeat(64),
        path: "/my docs/ñ".to_owned(),
    };
    let line = tree.encode();
    assert_eq!(
        line,
        format!("tree snapshot={} path=/my%20docs/%C3%B1\n", "a".repeat(64))
    );
    assert_eq!(Asked::decode(line.trim_end()).unwrap(), Asked::Tree(tree));
    for bad in [
        "snapshots now",
        "SNAPSHOTS",
        "tree",
        "tree snapshot=ab path=/",
        "nothing",
        "",
    ] {
        assert!(Asked::decode(bad).is_err(), "{bad:?}");
    }
    let snap = "a".repeat(64);
    for path in [
        "home", "/a//b", "/a/./b", "/a/../b", "/a/", "/a%00b", "/a%0Ab",
    ] {
        let line = format!("tree snapshot={snap} path={path}");
        assert!(Asked::decode(&line).is_err(), "{path}");
    }
    assert!(Asked::decode(&format!("tree snapshot={snap} path=/")).is_ok());
}

struct Listing;

impl Restorer for Listing {
    fn restore(
        &mut self,
        _: &RestoreRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        Ok(RestoreCounts::default())
    }
    fn snapshots(&mut self) -> Result<Snapshots, RestoreFailure> {
        Ok(Snapshots {
            rows: vec![snap_row(1)],
            truncated: false,
        })
    }
    fn tree(&mut self, request: &TreeRequest) -> Result<Tree, RestoreFailure> {
        if request.path == "/nothing" {
            return Err(RestoreFailure::Missing);
        }
        Ok(Tree {
            rows: vec![tree_row("a b")],
            ..Tree::default()
        })
    }
}

fn serve(line: &str) -> String {
    let (mut near, far) = UnixStream::pair().unwrap();
    near.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let class = thread::spawn(move || {
        serve_restore(&far, &mut Listing, || panic!("a list is not cancelled")).ok()
    });
    near.write_all(line.as_bytes()).unwrap();
    let mut reader = BufReader::new(&near);
    let mut head = String::new();
    reader.read_line(&mut head).unwrap();
    let rows = head
        .split(' ')
        .nth(1)
        .and_then(|c| c.strip_prefix("count="))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    for _ in 0..rows {
        reader.read_line(&mut head).unwrap();
    }
    class.join().unwrap();
    head
}

#[test]
fn the_class_answers_a_list_at_once_and_a_missing_path_with_a_word() {
    let snaps = serve("snapshots\n");
    assert_eq!(
        decode_snapshots(&snaps).unwrap().unwrap().rows,
        vec![snap_row(1)]
    );
    let line = TreeRequest {
        snapshot: "a".repeat(64),
        path: "/".to_owned(),
    }
    .encode();
    assert_eq!(
        decode_tree(&serve(&line)).unwrap().unwrap().rows,
        vec![tree_row("a b")]
    );
    let none = TreeRequest {
        snapshot: "a".repeat(64),
        path: "/nothing".to_owned(),
    }
    .encode();
    assert_eq!(serve(&none), "ERR missing\n");
}

/// The longest row that can be made, with every text as long as it may be and every byte escaped.
fn longest_snapshot() -> SnapshotRow {
    SnapshotRow {
        id: "f".repeat(64),
        time: i64::MIN,
        host: "\n".repeat(MAX_NAME),
        path: "\n".repeat(MAX_NAME),
        paths: usize::MAX,
    }
}

fn longest_entry() -> TreeRow {
    TreeRow {
        kind: Kind::Folder,
        size: u64::MAX,
        id: Some("f".repeat(64)),
        name: "\n".repeat(MAX_NAME),
    }
}

#[test]
fn the_bounds_of_a_row_and_of_a_reply_are_the_longest_that_can_be_made() {
    use sysdeck_backup_wire::{
        MAX_ENTRY_ROW, MAX_SNAPSHOT_ROW, MAX_SNAPSHOTS_REPLY, MAX_TREE_REPLY, decode_snapshots,
    };
    let snapshot = sysdeck_backup_wire::encode_snapshot(&longest_snapshot());
    assert_eq!(
        snapshot.len() - 1,
        MAX_SNAPSHOT_ROW,
        "a row of snapshots at its longest"
    );
    assert_eq!(
        sysdeck_backup_wire::decode_snapshot(snapshot.trim_end()).unwrap(),
        longest_snapshot()
    );
    let entry = sysdeck_backup_wire::encode_entry(&longest_entry());
    assert_eq!(
        entry.len() - 1,
        MAX_ENTRY_ROW,
        "a row of entries at its longest"
    );
    assert_eq!(
        sysdeck_backup_wire::decode_entry(entry.trim_end()).unwrap(),
        longest_entry()
    );
    let all = Snapshots {
        rows: vec![longest_snapshot(); MAX_SNAPSHOTS],
        truncated: true,
    };
    let text = encode_snapshots(&Ok(all.clone()));
    assert_eq!(
        MAX_SNAPSHOTS_REPLY - text.len(),
        64 - "OK count=1000 truncated=1\n".len()
    );
    assert_eq!(decode_snapshots(&text).unwrap(), Ok(all));
    let rows = Tree {
        rows: vec![longest_entry(); MAX_ENTRIES],
        truncated: true,
        hidden: u32::MAX,
    };
    let text = encode_tree(&Ok(rows.clone()));
    assert_eq!(
        MAX_TREE_REPLY - text.len(),
        64 - "OK count=5000 truncated=1 hidden=4294967295\n".len()
    );
    assert_eq!(decode_tree(&text).unwrap(), Ok(rows));
}

#[test]
fn an_id_that_is_not_64_lowercase_digits_is_not_an_id_in_any_row() {
    let good = sysdeck_backup_wire::encode_snapshot(&snap_row(1));
    let entry = sysdeck_backup_wire::encode_entry(&tree_row("x"));
    let id = "0".repeat(63) + "1";
    for bad in [
        id[1..].to_owned(),
        format!("{id}0"),
        id.replace('0', "A"),
        "g".repeat(64),
    ] {
        assert!(
            sysdeck_backup_wire::decode_snapshot(good.trim_end().replace(&id, &bad).as_str())
                .is_err(),
            "{bad}"
        );
        assert!(
            sysdeck_backup_wire::decode_entry(
                entry.trim_end().replace(&"c".repeat(64), &bad).as_str()
            )
            .is_err(),
            "{bad}"
        );
    }
}
