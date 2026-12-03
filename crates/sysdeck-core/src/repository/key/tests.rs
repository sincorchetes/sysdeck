//! Against keys made by GnuPG, whose fingerprints are those GnuPG gave.

use super::*;

const ONE: &[u8] = include_bytes!("../testdata/one.asc");
const TWO: &[u8] = include_bytes!("../testdata/two.asc");
const BOTH: &[u8] = include_bytes!("../testdata/both.asc");

fn compact(key: &Key) -> String {
    key.fingerprint().replace(' ', "")
}

#[test]
fn the_fingerprint_is_the_one_gnupg_gives() {
    let one = Key::read(ONE).unwrap();
    assert_eq!(compact(&one), "4B503113DDB5398359B1F72CDACBC5290EAC44F5");
    assert!(one.fingerprint().starts_with("4B50 3113 "));
    let two = Key::read(TWO).unwrap();
    assert_eq!(compact(&two), "06F23F2D406282E137A695EA06A45580F42A1459");
}

#[test]
fn what_is_written_again_is_the_armor_gnupg_wrote_and_the_binary_reads_the_same() {
    let one = Key::read(ONE).unwrap();
    assert_eq!(one.armored(), std::str::from_utf8(ONE).unwrap());
    assert_eq!(Key::read(&one.packets).unwrap(), one);
}

#[test]
fn a_file_with_two_keys_is_refused() {
    assert_eq!(Key::read(BOTH), Err(KeyError::SeveralKeys));
    let one = Key::read(ONE).unwrap().packets;
    let twice = [one.clone(), one].concat();
    assert_eq!(Key::read(&twice), Err(KeyError::SeveralKeys));
}

#[test]
fn what_is_not_one_public_key_is_refused() {
    let one = std::str::from_utf8(ONE).unwrap();
    let after = format!("{one}extra");
    let again = format!("{one}{one}");
    for text in [
        "",
        "hello",
        &after,
        &again,
        "-----BEGIN PGP PUBLIC KEY BLOCK-----",
    ] {
        assert!(Key::read(text.as_bytes()).is_err(), "{text:?}");
    }
    assert_eq!(Key::read(&[0x94, 1, 4]), Err(KeyError::Private));
    assert_eq!(Key::read(&[0x98, 1, 3]), Err(KeyError::Version));
    assert_eq!(Key::read(&vec![0; MAX_KEY + 1]), Err(KeyError::TooBig));
}

#[test]
fn a_cut_or_damaged_key_is_an_error_and_never_a_panic() {
    let packets = Key::read(ONE).unwrap().packets;
    for end in 0..packets.len() {
        let _ = Key::read(&packets[..end]);
    }
    for at in 0..packets.len() {
        let mut damaged = packets.clone();
        damaged[at] ^= 0xff;
        let _ = Key::read(&damaged);
    }
}
