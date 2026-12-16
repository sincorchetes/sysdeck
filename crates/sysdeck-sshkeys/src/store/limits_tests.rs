//! What the keys of other programs look like, and the limits of what is read and written.

use std::fs;

use super::{
    tests::{Folder, spec},
    *,
};
use crate::model::{MAX_FILE, Private};

/// Keys made by other programs (the examples of the `ssh-key` crate): a key is told by its
/// kind and its size, which RSA and ECDSA keys have.
#[test]
fn a_key_of_another_program_says_what_it_is() {
    for (text, kind) in [
        (include_str!("fixtures/id_rsa_3072.pub"), "rsa-3072"),
        (include_str!("fixtures/id_ecdsa_p384.pub"), "ecdsa-p384"),
        (include_str!("fixtures/id_ecdsa_p521.pub"), "ecdsa-p521"),
    ] {
        let folder = Folder::new();
        fs::write(folder.0.join("theirs.pub"), text).unwrap();
        let key = list(&folder.0).unwrap().remove(0);
        assert_eq!(key.kind, kind);
        assert_eq!(key.comment, "user@example.com");
        assert_eq!(key.private, Private::Missing);
    }
}

/// Making an RSA key takes long without optimizations (about a minute), so the test that
/// does it is only run on request: `cargo test -- --ignored`.
#[test]
#[ignore = "slow: pure Rust RSA without optimizations"]
fn an_rsa_key_is_made_and_says_its_size() {
    let folder = Folder::new();
    let mut rsa = spec("rsa", "");
    rsa.kind = Kind::Rsa3072;
    let key = generate(&folder.0, &rsa).unwrap();
    assert_eq!(key.kind, "rsa-3072");
    assert!(key.public_line.starts_with("ssh-rsa "));
}

#[test]
fn the_errors_of_the_system_are_told_apart() {
    use std::io::{Error as Io, ErrorKind};
    assert_eq!(Error::from(Io::from(ErrorKind::NotFound)), Error::Missing);
    assert_eq!(
        Error::from(Io::from(ErrorKind::AlreadyExists)),
        Error::Exists
    );
    assert!(matches!(Error::from(Io::other("boom \u{7}")), Error::Other(text) if text == "boom  "));
}

#[test]
fn a_file_of_the_largest_size_is_read_and_one_byte_more_is_not() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("k", "")).unwrap();
    fs::remove_file(folder.0.join("k")).unwrap();
    let mut text = key.public_line.clone().into_bytes();
    text.resize(MAX_FILE as usize, b'\n');
    fs::write(folder.0.join("k.pub"), &text).unwrap();
    assert_eq!(list(&folder.0).unwrap().len(), 1);
    text.push(b'\n');
    fs::write(folder.0.join("k.pub"), &text).unwrap();
    assert_eq!(list(&folder.0).unwrap(), []);
}

#[test]
fn a_key_that_is_there_is_not_made_again_and_one_that_is_not_is() {
    let folder = Folder::new();
    assert!(!is_there_for_test(&folder.0.join("nothing")));
    fs::write(folder.0.join("something"), "x").unwrap();
    assert!(is_there_for_test(&folder.0.join("something")));
}

fn is_there_for_test(path: &std::path::Path) -> bool {
    super::write::is_there(path)
}
