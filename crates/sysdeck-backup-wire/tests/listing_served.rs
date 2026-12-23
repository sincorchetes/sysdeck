//! The class that serves the lists: what it answers at once, and the longest rows it may send.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod listing_support;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use sysdeck_backup_wire::{
    Kind, MAX_ENTRIES, MAX_NAME, MAX_SNAPSHOTS, Progress, RestoreCounts, RestoreFailure,
    RestoreRequest, Restorer, SnapshotRow, Snapshots, Tree, TreeRequest, TreeRow, decode_snapshots,
    decode_tree, encode_snapshots, encode_tree, serve_restore,
};

use listing_support::{snap_row, tree_row};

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
