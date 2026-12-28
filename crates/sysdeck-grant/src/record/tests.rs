#![allow(clippy::unwrap_used)]

use super::*;
use crate::files::Kind;

fn before(uid: u32, gid: u32, mode: u32) -> Before {
    Before { uid, gid, mode }
}

#[test]
fn a_record_is_read_back_as_it_was_written() {
    let mut record = Record::default();
    assert!(record.add("/etc/group", before(0, 0, 0o644)));
    assert!(record.add("/etc/gshadow", before(0, 42, 0o640)));
    assert!(record.add("/etc/yum.repos.d", before(0, 0, 0o1755)));
    assert!(record.add("/etc/a b/c d.repo", before(u32::MAX, u32::MAX, 0o7777)));
    let text = record.render();
    assert_eq!(
        text,
        "sysdeck-grant before 1\n\
         4294967295 4294967295 7777 /etc/a b/c d.repo\n\
         0 0 0644 /etc/group\n\
         0 42 0640 /etc/gshadow\n\
         0 0 1755 /etc/yum.repos.d\n"
    );
    assert_eq!(Record::parse(&text).unwrap(), record);
    assert_eq!(record.len(), 4);
    assert!(!record.is_empty());
    assert_eq!(record.get("/etc/gshadow"), Some(before(0, 42, 0o640)));
    assert_eq!(record.get("/etc/shadow"), None);
}

#[test]
fn an_empty_record_is_its_header_alone() {
    let record = Record::default();
    assert!(record.is_empty());
    assert_eq!(record.render(), "sysdeck-grant before 1\n");
    assert_eq!(Record::parse("sysdeck-grant before 1\n").unwrap(), record);
}

#[test]
fn what_was_there_first_is_kept_and_what_is_no_path_is_not_added() {
    let mut record = Record::default();
    assert!(record.add("/etc/group", before(0, 0, 0o644)));
    assert!(!record.add("/etc/group", before(0, 7, 0o664)));
    assert_eq!(record.get("/etc/group"), Some(before(0, 0, 0o644)));
    for path in ["", "etc/group", "/etc/a\nb", "/etc/a\u{1b}b", "/etc/a\u{0}"] {
        assert!(!record.add(path, before(0, 0, 0)), "{path:?}");
    }
    let longest = format!("/{}", "a".repeat(LONGEST_PATH - 1));
    assert!(record.add(&longest, before(0, 0, 0)));
    assert!(!record.add(&format!("{longest}a"), before(0, 0, 0)));
    assert_eq!(record.len(), 2);
}

#[test]
fn how_a_path_was_is_its_owner_group_and_mode() {
    let meta = Meta {
        uid: 3,
        gid: 4,
        mode: 0o640,
        kind: Kind::File,
    };
    assert_eq!(Before::of(meta), before(3, 4, 0o640));
}

#[test]
fn what_is_not_exactly_a_record_is_refused() {
    let head = "sysdeck-grant before 1\n";
    for text in [
        "",
        "sysdeck-grant before 1",
        "sysdeck-grant before 2\n",
        " sysdeck-grant before 1\n",
        "sysdeck-grant before 1\r\n",
    ] {
        assert!(Record::parse(text).is_err(), "{text:?}");
    }
    for body in [
        "0 0 0644 /etc/group",
        "0 0 0644 /etc/group\n\n",
        "\n",
        "0 0 0644\n",
        "0 0 644 /etc/group\n",
        "0 0 00644 /etc/group\n",
        "0 0 0648 /etc/group\n",
        "0 0 +644 /etc/group\n",
        "+0 0 0644 /etc/group\n",
        "-1 0 0644 /etc/group\n",
        "00 0 0644 /etc/group\n",
        "01 0 0644 /etc/group\n",
        "0 4294967296 0644 /etc/group\n",
        " 0 0644 /etc/group\n",
        "0  0 0644 /etc/group\n",
        "0 0 0644 etc/group\n",
        "0 0 0644 \n",
        "0 0 0644  /etc/group\n",
        "0 0 0644 /etc/a\tb\n",
        "0 0 0644 /etc/group\n0 0 0600 /etc/group\n",
        "x 0 0644 /etc/group\n",
    ] {
        let text = format!("{head}{body}");
        assert!(Record::parse(&text).is_err(), "{body:?}");
    }
    assert!(Record::parse(&format!("{head}10 0 0644 /etc/group\n")).is_ok());
}

#[test]
fn a_record_has_at_most_so_many_paths_and_bytes() {
    let mut text = String::from("sysdeck-grant before 1\n");
    for n in 0..MOST_PATHS {
        text.push_str(&format!("0 0 0644 /etc/{n}\n"));
    }
    assert_eq!(Record::parse(&text).unwrap().len(), MOST_PATHS);
    text.push_str("0 0 0644 /etc/one-more\n");
    assert!(Record::parse(&text).is_err());

    let mut full = Record::default();
    let name = "a".repeat(LONGEST_PATH - 6);
    for n in 0..MOST_PATHS {
        assert!(full.add(
            &format!("/{n:04}/{name}"),
            before(u32::MAX, u32::MAX, 0o7777)
        ));
    }
    let rendered = full.render();
    assert_eq!(
        rendered.len(),
        MOST_BYTES,
        "the bound is the fullest record"
    );
    assert_eq!(Record::parse(&rendered).unwrap(), full);
    assert!(Record::parse(&format!("{rendered} ")).is_err());
}
