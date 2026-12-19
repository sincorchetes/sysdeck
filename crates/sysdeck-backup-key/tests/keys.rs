#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_key::{FakeRandom, KeyError, RandomSource, Secret, Urandom, system_key};

#[test]
fn the_system_key_is_32_random_bytes_written_as_64_hex_digits() {
    let mut random = FakeRandom::new(&[0x00, 0x01, 0xAB, 0xFF]);
    let key = system_key(&mut random).unwrap();
    assert_eq!(random.given, 32, "exactly the bytes of a key, and no more");
    let text = std::str::from_utf8(key.expose()).unwrap();
    assert_eq!(text.len(), 64);
    assert_eq!(
        text,
        "0001abff0001abff0001abff0001abff0001abff0001abff0001abff0001abff"
    );
    assert!(
        text.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
}

#[test]
fn two_keys_from_the_system_are_not_the_same_and_a_system_with_no_bytes_makes_none() {
    let (one, two) = (
        system_key(&mut Urandom).unwrap(),
        system_key(&mut Urandom).unwrap(),
    );
    assert_ne!(one.expose(), two.expose());
    assert_eq!(
        system_key(&mut FakeRandom::new(&[])).err(),
        Some(KeyError::Random)
    );
    let mut bytes = [0u8; 16];
    Urandom.fill(&mut bytes).unwrap();
    assert_ne!(
        bytes, [0u8; 16],
        "16 zero bytes from urandom are not going to happen"
    );
}

#[test]
fn a_secret_is_bounded_and_prints_nothing() {
    assert!(Secret::new(Vec::new()).is_err());
    assert!(Secret::new(vec![1; 4097]).is_err());
    let secret = Secret::new(vec![7; 4096]).unwrap();
    assert_eq!((secret.len(), secret.is_empty()), (4096, false));
    assert_eq!(format!("{secret:?}"), "<hidden>");
    assert_eq!(Secret::new(vec![1]).unwrap().expose(), [1]);
}
