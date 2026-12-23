#![allow(clippy::unwrap_used)]

use super::*;

fn entry(kind: Kind, path: &str) -> Entry {
    Entry {
        kind,
        path: path.to_owned(),
    }
}

fn sample() -> Index {
    Index {
        scanned_at: 1_766_500_000,
        partial: false,
        skipped: 7,
        entries: vec![
            entry(Kind::Directory, "Documents"),
            entry(Kind::File, "Documents/report final.txt"),
            entry(Kind::Other, ".config/link"),
            entry(Kind::File, "日本/ñandú"),
        ],
    }
}

/// A header with `count` entries, then the bytes given.
fn raw(flags: u16, count: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&5_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(body);
    bytes
}

/// One entry, as the file says it.
fn one(kind: u8, path: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend_from_slice(&u16::try_from(path.len()).unwrap().to_le_bytes());
    bytes.extend_from_slice(path);
    bytes
}

#[test]
fn an_index_is_written_and_read_back_the_same() {
    let index = sample();
    assert_eq!(decode(&encode(&index).unwrap()), Ok(index));
}

#[test]
fn an_empty_index_and_a_partial_one_are_indexes() {
    let empty = Index::default();
    assert_eq!(decode(&encode(&empty).unwrap()), Ok(empty));
    let partial = Index {
        partial: true,
        ..sample()
    };
    let read = decode(&encode(&partial).unwrap()).unwrap();
    assert!(read.partial);
    assert!(!decode(&encode(&sample()).unwrap()).unwrap().partial);
}

#[test]
fn the_header_is_where_the_record_says() {
    let bytes = encode(&Index::default()).unwrap();
    assert_eq!(bytes.len(), HEADER_BYTES);
    assert_eq!(&bytes[..8], b"SDFINDIX");
    assert_eq!(&bytes[8..10], &1_u16.to_le_bytes());
    let one = encode(&Index {
        entries: vec![entry(Kind::Directory, "ab")],
        ..Index::default()
    })
    .unwrap();
    assert_eq!(&one[HEADER_BYTES..], &[1, 2, 0, b'a', b'b']);
}

#[test]
fn every_cut_of_an_index_is_an_error_and_never_a_panic() {
    let bytes = encode(&sample()).unwrap();
    for length in 0..bytes.len() {
        assert_eq!(
            decode(&bytes[..length]),
            Err(Error::Truncated),
            "cut at {length}"
        );
    }
}

#[test]
fn bytes_after_the_last_entry_are_refused() {
    let mut bytes = encode(&sample()).unwrap();
    bytes.push(0);
    assert_eq!(decode(&bytes), Err(Error::TrailingBytes));
}

#[test]
fn what_does_not_start_as_an_index_is_not_one() {
    assert_eq!(decode(b""), Err(Error::Truncated));
    assert_eq!(decode(b"SDFIND"), Err(Error::Truncated));
    assert_eq!(decode(&[0; 64]), Err(Error::BadMagic));
    assert_eq!(decode(b"SDFINDIXX"), Err(Error::Truncated));
    let mut bytes = encode(&sample()).unwrap();
    bytes[0] = b'X';
    assert_eq!(decode(&bytes), Err(Error::BadMagic));
    bytes[0] = b'S';
    bytes[7] = b'Y';
    assert_eq!(decode(&bytes), Err(Error::BadMagic));
}

#[test]
fn another_version_is_not_guessed() {
    for version in [0_u16, 2, 0xffff] {
        let mut bytes = encode(&sample()).unwrap();
        bytes[8..10].copy_from_slice(&version.to_le_bytes());
        assert_eq!(decode(&bytes), Err(Error::UnknownVersion(version)));
    }
}

#[test]
fn a_flag_that_is_not_defined_is_refused() {
    for flags in [2_u16, 3, 0x8000, 0xffff] {
        assert_eq!(
            decode(&raw(flags, 0, &[])),
            Err(Error::BadFlags),
            "{flags:#x}"
        );
    }
    assert_eq!(decode(&raw(0, 0, &[])).map(|i| i.partial), Ok(false));
    assert_eq!(decode(&raw(1, 0, &[])).map(|i| i.partial), Ok(true));
}

#[test]
fn a_count_that_the_bytes_cannot_hold_is_an_error_and_makes_no_room() {
    assert_eq!(decode(&raw(0, u32::MAX, &[])), Err(Error::TooManyEntries));
    assert_eq!(
        decode(&raw(0, u32::try_from(MAX_ENTRIES).unwrap() + 1, &[])),
        Err(Error::TooManyEntries)
    );
    // The most that is allowed, and no bytes for it: it fails where the bytes end.
    assert_eq!(
        decode(&raw(0, u32::try_from(MAX_ENTRIES).unwrap(), &[])),
        Err(Error::Truncated)
    );
    assert_eq!(decode(&raw(0, 3, &one(0, b"a"))), Err(Error::Truncated));
}

#[test]
fn the_room_that_is_made_is_never_more_than_the_bytes_could_fill() {
    assert_eq!(room_for(0, 1000), 0);
    assert_eq!(room_for(10, 0), 0);
    assert_eq!(room_for(10, 3), 0);
    assert_eq!(room_for(10, 4), 1);
    assert_eq!(room_for(10, 39), 9);
    assert_eq!(room_for(10, 40), 10);
    assert_eq!(room_for(10, 4000), 10);
    assert_eq!(room_for(MAX_ENTRIES, 8), 2);
}

#[test]
fn the_limits_are_exact() {
    assert!(within_entry_limit(0));
    assert!(within_entry_limit(MAX_ENTRIES));
    assert!(!within_entry_limit(MAX_ENTRIES + 1));
    assert!(fits_in_file(0));
    assert!(fits_in_file(MAX_FILE_BYTES));
    assert!(!fits_in_file(MAX_FILE_BYTES + 1));
}

#[test]
fn a_kind_that_is_not_defined_is_refused_where_it_is() {
    let body = [one(0, b"a"), one(3, b"b")].concat();
    assert_eq!(decode(&raw(0, 2, &body)), Err(Error::BadKind { at: 1 }));
    let body = [one(0, b"a"), one(1, b"b"), one(2, b"c")].concat();
    assert_eq!(decode(&raw(0, 3, &body)).map(|i| i.entries.len()), Ok(3));
    assert_eq!(
        decode(&raw(0, 1, &one(255, b"a"))),
        Err(Error::BadKind { at: 0 })
    );
}

#[test]
fn a_path_that_cannot_be_one_is_refused_where_it_is() {
    for (at, bad) in [
        b"".as_slice(),
        b"/etc",
        b"a/",
        b"a//b",
        b"..",
        b"a/../b",
        b"a/./b",
        b"a\0b",
        &[0xff, 0xfe],
        &[b'a', 0xc3],
    ]
    .into_iter()
    .enumerate()
    {
        let body = [one(0, b"ok"), one(0, bad)].concat();
        assert_eq!(
            decode(&raw(0, 2, &body)),
            Err(Error::BadPath { at: 1 }),
            "case {at}: {bad:?}"
        );
    }
}

#[test]
fn a_length_longer_than_a_path_may_be_is_refused_before_it_is_read() {
    let mut body = vec![0_u8];
    body.extend_from_slice(&(u16::try_from(MAX_PATH_BYTES).unwrap() + 1).to_le_bytes());
    body.extend(std::iter::repeat_n(b'a', MAX_PATH_BYTES + 1));
    assert_eq!(decode(&raw(0, 1, &body)), Err(Error::BadPath { at: 0 }));
    let mut body = vec![0_u8];
    body.extend_from_slice(&u16::MAX.to_le_bytes());
    assert_eq!(decode(&raw(0, 1, &body)), Err(Error::BadPath { at: 0 }));
    let longest = "a".repeat(MAX_PATH_BYTES);
    assert_eq!(
        decode(&raw(0, 1, &one(0, longest.as_bytes()))).map(|i| i.entries.len()),
        Ok(1)
    );
}

#[test]
fn a_length_that_passes_the_end_is_truncation() {
    let mut body = vec![0_u8];
    body.extend_from_slice(&50_u16.to_le_bytes());
    body.extend_from_slice(b"short");
    assert_eq!(decode(&raw(0, 1, &body)), Err(Error::Truncated));
}

#[test]
fn what_cannot_be_read_back_is_not_written() {
    let bad = |path: &str| Index {
        entries: vec![entry(Kind::File, "fine"), entry(Kind::File, path)],
        ..Index::default()
    };
    for path in [
        "",
        "/abs",
        "a/../b",
        "x\0y",
        &"a".repeat(MAX_PATH_BYTES + 1),
    ] {
        assert_eq!(
            encode(&bad(path)),
            Err(Error::BadPath { at: 1 }),
            "{path:?}"
        );
    }
}

#[test]
fn the_bounds_are_the_ones_of_the_record() {
    assert_eq!(MAX_FILE_BYTES, 268_435_456);
    assert_eq!(MAX_ENTRIES, 2_000_000);
    assert_eq!(MAX_PATH_BYTES, 4096);
}

#[test]
fn the_size_that_is_estimated_is_the_size_that_is_written() {
    for index in [Index::default(), sample()] {
        assert_eq!(encoded_size(&index), encode(&index).unwrap().len());
    }
    assert_eq!(encoded_size(&Index::default()), HEADER_BYTES);
    let one = Index {
        entries: vec![entry(Kind::File, "abc")],
        ..Index::default()
    };
    assert_eq!(encoded_size(&one), HEADER_BYTES + 3 + 3);
}

#[test]
fn checking_says_the_size_and_writing_to_a_stream_gives_the_same_bytes_as_encoding() {
    for index in [Index::default(), sample()] {
        let size = check(&index).unwrap();
        let mut streamed = Vec::new();
        write_to(&index, &mut streamed).unwrap();
        assert_eq!(streamed.len(), size);
        assert_eq!(streamed, encode(&index).unwrap());
    }
}

#[test]
fn checking_refuses_what_could_not_be_read_back_before_anything_is_written() {
    let bad = Index {
        entries: vec![entry(Kind::File, "ok"), entry(Kind::File, "../out")],
        ..Index::default()
    };
    assert_eq!(check(&bad), Err(Error::BadPath { at: 1 }));
}
