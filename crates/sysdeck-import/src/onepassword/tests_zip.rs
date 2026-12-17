//! The zip is untrusted: the members, the sizes it declares and the bytes that are not a zip.

use super::member::{MAX_MEMBERS, MAX_UNCOMPRESSED};
use super::tests::{pux, zip_of};
use crate::{Error, Format, read};

const PUX: Option<Format> = Some(Format::OnePasswordPux);

#[test]
fn only_export_data_is_read_and_the_others_may_be_what_they_like() {
    let bytes = zip_of(&[
        ("files/a.png", &[0_u8; 100]),
        ("export.attributes", b"not json"),
        ("export.data", br#"{"accounts":[]}"#),
    ]);
    assert!(read(&bytes, PUX).unwrap().entries.is_empty());
}

#[test]
fn a_zip_without_export_data_is_not_a_pux() {
    let bytes = zip_of(&[("export.attributes", b"{}"), ("dir/export.data", b"{}")]);
    assert_eq!(read(&bytes, PUX).unwrap_err(), Error::NotRecognised);
    assert_eq!(read(&bytes, None).unwrap_err(), Error::NotRecognised);
}

#[test]
fn bytes_that_are_not_a_zip_are_an_error_and_never_a_panic() {
    assert_eq!(read(b"", PUX).unwrap_err(), Error::NotRecognised);
    assert_eq!(read(b"plain text", PUX).unwrap_err(), Error::NotRecognised);
    let whole = pux(r#"{"accounts":[]}"#);
    for cut in [4, 10, whole.len() / 2, whole.len() - 1] {
        let error = read(&whole[..cut], PUX).unwrap_err();
        assert!(matches!(error, Error::Malformed(_)), "{cut}: {error:?}");
    }
    let mut noisy = whole.clone();
    noisy.extend_from_slice(b"PK\x03\x04junk");
    let _ = read(&noisy, PUX);
    let mut broken = whole;
    let middle = broken.len() / 2;
    broken[middle..].fill(0xA5);
    assert!(matches!(read(&broken, PUX), Err(Error::Malformed(_))));
}

#[test]
fn a_member_with_a_long_text_is_read() {
    let json = format!(r#"{{"accounts":[],"pad":"{}"}}"#, "a".repeat(1000));
    assert!(read(&pux(&json), PUX).is_ok());
}

#[test]
fn the_members_are_at_most_sixty_four() {
    let names: Vec<String> = (0..MAX_MEMBERS).map(|n| format!("f{n}")).collect();
    let mut members: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    members[MAX_MEMBERS - 1] = ("export.data", b"{}");
    assert!(read(&zip_of(&members), PUX).is_ok(), "64 are fine");
    members.push(("one more", b"x"));
    let error = read(&zip_of(&members), PUX).unwrap_err();
    assert!(
        matches!(&error, Error::Malformed(m) if m.contains("65 members")),
        "{error:?}"
    );
}

#[test]
fn a_member_that_would_be_too_big_once_uncompressed_is_refused_by_what_it_says() {
    assert_eq!(MAX_UNCOMPRESSED, 64 * 1024 * 1024);
    let mut json = br#"{"accounts":[],"pad":""#.to_vec();
    json.resize(usize::try_from(MAX_UNCOMPRESSED).unwrap() + 1, b'a');
    let bomb = zip_of(&[("export.data", &json)]);
    assert!(bomb.len() < 200_000, "it is small: {}", bomb.len());
    let error = read(&bomb, PUX).unwrap_err();
    assert!(
        matches!(&error, Error::Malformed(m) if m.contains("at most 67108864")),
        "{error:?}"
    );
}

/// The zip with the size of the member in its central directory changed to `size`.
fn lying_about_the_size(mut bytes: Vec<u8>, size: u32) -> Vec<u8> {
    let central = bytes
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .expect("a central directory");
    bytes[central + 24..central + 28].copy_from_slice(&size.to_le_bytes());
    bytes
}

#[test]
fn a_header_that_lies_about_the_size_is_an_error_and_never_more_memory() {
    let json = format!(r#"{{"accounts":[],"pad":"{}"}}"#, "a".repeat(5000));
    let whole = pux(&json);
    for size in [10, u32::try_from(json.len()).unwrap() - 1, u32::MAX] {
        let error = read(&lying_about_the_size(whole.clone(), size), PUX).unwrap_err();
        assert!(matches!(error, Error::Malformed(_)), "{size}: {error:?}");
    }
}

#[test]
fn the_reader_never_gives_more_than_the_member_declares() {
    let valid = r#"{"accounts":[]}"#;
    let json = format!("{valid}{}", " ".repeat(5000));
    let size = u32::try_from(valid.len()).unwrap();
    let error = read(&lying_about_the_size(pux(&json), size), PUX).unwrap_err();
    assert!(matches!(error, Error::Malformed(_)), "{error:?}");
}

#[test]
fn a_member_of_exactly_the_most_is_read() {
    let mut json = br#"{"accounts":[],"pad":""#.to_vec();
    json.resize(usize::try_from(MAX_UNCOMPRESSED).unwrap() - 2, b'a');
    json.extend_from_slice(b"\"}");
    assert_eq!(json.len() as u64, MAX_UNCOMPRESSED);
    assert!(read(&zip_of(&[("export.data", &json)]), PUX).is_ok());
}
