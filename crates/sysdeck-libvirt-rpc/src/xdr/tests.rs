use super::*;
use crate::error::Error;

#[test]
fn words_are_big_endian() {
    let mut out = Writer::new();
    out.u32(1).i32(-2).u64(3).i64(-4).bool(true).bool(false);
    let bytes = out.into_bytes();
    assert_eq!(&bytes[..4], &[0, 0, 0, 1]);
    assert_eq!(&bytes[4..8], &[0xFF, 0xFF, 0xFF, 0xFE]);
    assert_eq!(bytes.len(), 4 + 4 + 8 + 8 + 4 + 4);
    let mut reader = Reader::new(&bytes);
    assert_eq!(reader.u32(), Ok(1));
    assert_eq!(reader.i32(), Ok(-2));
    assert_eq!(reader.u64(), Ok(3));
    assert_eq!(reader.i64(), Ok(-4));
    assert_eq!(reader.bool(), Ok(true));
    assert_eq!(reader.bool(), Ok(false));
    assert_eq!(reader.finish(), Ok(()));
}

#[test]
fn only_zero_and_one_are_booleans() {
    assert_eq!(Reader::new(&[0, 0, 0, 2]).bool(), Err(Error::BadBool(2)));
}

#[test]
fn strings_and_opaques_are_padded_to_four_bytes() {
    for (text, total) in [("", 4), ("a", 8), ("abcd", 8), ("abcde", 12)] {
        let mut out = Writer::new();
        out.string("name", text, 16).unwrap();
        let bytes = out.into_bytes();
        assert_eq!(bytes.len(), total, "{text:?}");
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.string("name", 16), Ok(text));
        assert_eq!(reader.finish(), Ok(()));
    }
}

#[test]
fn a_value_of_fixed_size_is_padded_too() {
    let mut out = Writer::new();
    out.fixed(&[7; 5]);
    let bytes = out.into_bytes();
    assert_eq!(bytes, [7, 7, 7, 7, 7, 0, 0, 0]);
    assert_eq!(Reader::new(&bytes).fixed::<5>(), Ok([7; 5]));
    assert_eq!(
        Reader::new(&[7, 7, 7, 7, 7, 0, 1, 0]).fixed::<5>(),
        Err(Error::BadPadding)
    );
}

#[test]
fn the_limit_is_inclusive_and_checked_before_the_data_is_looked_at() {
    let mut bytes = Vec::from(16u32.to_be_bytes());
    bytes.extend_from_slice(&[b'a'; 16]);
    assert_eq!(
        Reader::new(&bytes).string("name", 16),
        Ok("a".repeat(16).as_str())
    );
    assert_eq!(
        Reader::new(&bytes).string("name", 15),
        Err(Error::TooLong {
            what: "name",
            len: 16,
            max: 15
        })
    );
    let lying = u32::MAX.to_be_bytes();
    assert_eq!(
        Reader::new(&lying).opaque("blob", 1 << 20),
        Err(Error::TooLong {
            what: "blob",
            len: u64::from(u32::MAX),
            max: 1 << 20
        })
    );
    assert_eq!(
        Reader::new(&16u32.to_be_bytes()).opaque("blob", 16),
        Err(Error::Truncated)
    );
}

#[test]
fn the_writer_keeps_the_same_bounds() {
    let mut out = Writer::new();
    assert!(out.string("name", "abcd", 4).is_ok());
    assert_eq!(
        out.string("name", "abcde", 4).err(),
        Some(Error::TooLong {
            what: "name",
            len: 5,
            max: 4
        })
    );
    assert_eq!(
        out.string("name", "a\0b", 4).err(),
        Some(Error::EmbeddedNul)
    );
    assert_eq!(
        out.opaque("blob", &[0; 3], 2).err(),
        Some(Error::TooLong {
            what: "blob",
            len: 3,
            max: 2
        })
    );
}

#[test]
fn text_must_be_utf8_without_a_nul() {
    let bad = [0, 0, 0, 2, 0xC3, 0x28, 0, 0];
    assert_eq!(Reader::new(&bad).string("name", 8), Err(Error::BadUtf8));
    let nul = [0, 0, 0, 1, 0, 0, 0, 0];
    assert_eq!(Reader::new(&nul).string("name", 8), Err(Error::EmbeddedNul));
    let accent = "ñ";
    let mut out = Writer::new();
    out.string("name", accent, 8).unwrap();
    assert_eq!(Reader::new(&out.into_bytes()).string("name", 8), Ok(accent));
}

#[test]
fn padding_that_is_not_zero_is_refused() {
    assert_eq!(
        Reader::new(&[0, 0, 0, 1, b'a', 0, 9, 0]).string("name", 8),
        Err(Error::BadPadding)
    );
    assert_eq!(
        Reader::new(&[0, 0, 0, 1, b'a', 0, 0]).string("name", 8),
        Err(Error::Truncated)
    );
}

#[test]
fn a_count_cannot_promise_more_than_the_data_holds() {
    let mut bytes = Vec::from(3u32.to_be_bytes());
    bytes.extend_from_slice(&[0; 12]);
    assert_eq!(Reader::new(&bytes).count("items", 3, 4), Ok(3));
    assert_eq!(
        Reader::new(&bytes).count("items", 3, 5),
        Err(Error::Truncated)
    );
    assert_eq!(
        Reader::new(&bytes).count("items", 2, 4),
        Err(Error::TooLong {
            what: "items",
            len: 3,
            max: 2
        })
    );
    let huge = u32::MAX.to_be_bytes();
    assert!(
        Reader::new(&huge)
            .count("items", usize::MAX, usize::MAX)
            .is_err()
    );
}

#[test]
fn an_optional_value_is_a_boolean_and_then_the_value() {
    let mut reader = Reader::new(&[0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 9]);
    assert_eq!(reader.optional(|r| r.u32()), Ok(None));
    assert_eq!(reader.optional(|r| r.u32()), Ok(Some(9)));
    assert_eq!(
        Reader::new(&[0, 0, 0, 1]).optional(|r| r.u32()),
        Err(Error::Truncated)
    );
}

#[test]
fn what_is_left_after_the_value_is_an_error() {
    let mut reader = Reader::new(&[0, 0, 0, 1, 0, 0]);
    assert_eq!(reader.remaining(), 6);
    reader.u32().unwrap();
    assert_eq!(reader.remaining(), 2);
    assert_eq!(reader.finish(), Err(Error::TrailingBytes(2)));
}

#[test]
fn a_short_word_is_truncated() {
    for len in 0..4 {
        assert_eq!(
            Reader::new(&[0; 3][..len.min(3)]).u32(),
            Err(Error::Truncated)
        );
    }
    assert_eq!(Reader::new(&[0; 7]).u64(), Err(Error::Truncated));
}
