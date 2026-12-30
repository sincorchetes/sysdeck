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

#[test]
fn a_packet_of_the_new_format_says_a_length_of_two_octets() {
    // ((first - 192) << 8) + second + 192: 192 and 108 are 300, 193 and 0 are 448.
    for (first, second, length) in [(192u8, 108u8, 300usize), (193, 0, 448), (223, 255, 8383)] {
        let body = vec![7u8; length];
        let mut data = vec![0xC6, first, second];
        data.extend(&body);
        data.push(9);
        assert_eq!(packet(&data), Some((6, body.as_slice(), &[9u8][..])));
        assert_eq!(
            packet(&data[..data.len() - 2]),
            None,
            "a packet that is cut"
        );
    }
}

/// A packet in the new format: its tag and its body.
fn packet_of(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xc0 | tag, u8::try_from(body.len()).unwrap()];
    bytes.extend_from_slice(body);
    bytes
}

/// A key of version 4, with `subkeys` subkeys, each with its binding signature.
fn synthetic(subkeys: u8) -> Vec<u8> {
    let mut file = packet_of(PUBLIC_KEY, &[4, 0, 0, 0, 1, 1, 0xaa]);
    file.extend(packet_of(USER_ID, b"vendor"));
    for n in 0..subkeys {
        file.extend(packet_of(PUBLIC_SUBKEY, &[4, 0, 0, 0, 2, 1, n]));
        file.extend(packet_of(SIGNATURE, &[4, 0x18]));
    }
    file
}

#[test]
fn the_subkeys_are_named_with_the_key_and_too_many_are_refused() {
    let plain = Key::read(&synthetic(0)).unwrap();
    assert!(plain.subkeys().is_empty());
    assert_eq!(plain.described(), plain.fingerprint());
    let two = Key::read(&synthetic(2)).unwrap();
    let subkeys = two.subkeys();
    assert_eq!(subkeys.len(), 2);
    assert_ne!(subkeys[0], subkeys[1]);
    assert_ne!(subkeys[0], two.fingerprint());
    assert_eq!(
        two.fingerprint(),
        plain.fingerprint(),
        "the subkeys are not in it"
    );
    assert_eq!(
        two.described(),
        format!(
            "{} (subkeys: {}, {})",
            two.fingerprint(),
            subkeys[0],
            subkeys[1]
        )
    );
    let most = u8::try_from(MAX_SUBKEYS).unwrap();
    assert_eq!(
        Key::read(&synthetic(most)).unwrap().subkeys().len(),
        MAX_SUBKEYS
    );
    assert_eq!(Key::read(&synthetic(most + 1)), Err(KeyError::Subkeys));
    let mut v3 = synthetic(0);
    v3.extend(packet_of(PUBLIC_SUBKEY, &[3, 0, 0, 0, 2, 1, 9]));
    assert_eq!(Key::read(&v3), Err(KeyError::Version));
}
