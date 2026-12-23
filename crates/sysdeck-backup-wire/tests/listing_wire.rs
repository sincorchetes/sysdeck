//! The lists of the class: what is escaped, what is bounded, and what a cut list says.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod listing_support;

use sysdeck_backup_wire::{
    Asked, Kind, MAX_ENTRIES, MAX_NAME, MAX_SNAPSHOTS, RestoreFailure, SNAPSHOTS, Snapshots, Tree,
    TreeRequest, TreeRow, decode_snapshots, decode_text, decode_tree, encode_snapshots,
    encode_text, encode_tree,
};

use listing_support::{snap_row, tree_row};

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
