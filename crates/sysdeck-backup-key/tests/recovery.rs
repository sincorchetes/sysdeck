#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_key::{Challenge, FakeRandom, GROUPS, KeyError, RecoveryKey};

fn key_from(bytes: &[u8]) -> RecoveryKey {
    RecoveryKey::generate(&mut FakeRandom::new(bytes)).unwrap()
}

fn counting() -> RecoveryKey {
    // 0, 1, 2, 3, 4, 5, 6, 7 in groups of five bits, then zeros.
    let mut bytes = vec![0x00, 0x44, 0x32, 0x14, 0xC7];
    bytes.extend([0u8; 20]);
    key_from(&bytes)
}

#[test]
fn the_key_is_200_bits_in_8_groups_of_5_and_uses_exactly_25_bytes() {
    let mut random = FakeRandom::new(&[0xFF]);
    let key = RecoveryKey::generate(&mut random).unwrap();
    assert_eq!(random.given, 25);
    assert_eq!(
        key.shown(),
        "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ"
    );
    assert_eq!(
        counting().shown(),
        "01234-56700-00000-00000-00000-00000-00000-00000"
    );
    assert_eq!(GROUPS, 8);
    assert_eq!(counting().shown().len(), 47);
    assert_eq!(format!("{:?}", counting()), "<hidden>");
}

#[test]
fn what_is_shown_is_the_password_of_the_second_key_as_it_is() {
    let key = counting();
    assert_eq!(key.password().unwrap().expose(), key.shown().as_bytes());
    assert_eq!(
        RecoveryKey::generate(&mut FakeRandom::new(&[])).err(),
        Some(KeyError::Random)
    );
}

#[test]
fn a_key_typed_by_a_person_is_forgiven_what_a_person_gets_wrong_and_nothing_else() {
    let key = counting();
    for text in [
        "01234-56700-00000-00000-00000-00000-00000-00000",
        "0123456700000000000000000000000000000000",
        "01234 56700 00000 00000 00000 00000 00000 00000",
        "O1234-56700-OOOOO-00000-00000-00000-00000-00000",
        "  01234-56700-00000-00000-00000-00000-00000-00000 ",
    ] {
        assert_eq!(
            RecoveryKey::parse(text).unwrap().shown(),
            key.shown(),
            "{text:?}"
        );
    }
    let mixed = RecoveryKey::parse("abcde-fghjk-mnpqr-stvwx-yz012-3456o-i1l01-23456").unwrap();
    assert_eq!(
        mixed.shown(),
        "ABCDE-FGHJK-MNPQR-STVWX-YZ012-34560-11101-23456"
    );
    for bad in [
        "",
        "01234-56700",
        "01234-56700-00000-00000-00000-00000-00000-00000-0",
        "01234-56700-00000-00000-00000-00000-00000-0000U",
        "01234-56700-00000-00000-00000-00000-00000-0000!",
        "01234-56700-00000-00000-00000-00000-00000-0000\u{e9}",
    ] {
        assert!(RecoveryKey::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_challenge_asks_for_two_different_groups_in_order() {
    let mut random = FakeRandom::new(&[3, 1]);
    let challenge = Challenge::draw(&mut random).unwrap();
    assert_eq!(
        challenge.positions(),
        (2, 4),
        "bytes 3 and 1 are positions 4 and 2, in order"
    );
    // A byte is a position (256 is a multiple of 8): 255 is the eighth, 248 the first.
    let mut edge = FakeRandom::new(&[255, 248]);
    assert_eq!(Challenge::draw(&mut edge).unwrap().positions(), (1, 8));
    assert_eq!(
        edge.given, 2,
        "a byte for each position, and no more when they differ"
    );
    // The same position twice is drawn again.
    let mut repeated = FakeRandom::new(&[0, 8, 16, 3]);
    assert_eq!(Challenge::draw(&mut repeated).unwrap().positions(), (1, 4));
    assert_eq!(
        Challenge::draw(&mut FakeRandom::new(&[])).err(),
        Some(KeyError::Random)
    );
}

#[test]
fn every_draw_is_two_different_positions_within_the_key() {
    for a in 0..=255u8 {
        for b in [0u8, 7, 100, 200] {
            let challenge = Challenge::draw(&mut FakeRandom::new(&[a, b, 5, 6, 7])).unwrap();
            let (x, y) = challenge.positions();
            assert!(
                x < y && (1..=GROUPS).contains(&x) && (1..=GROUPS).contains(&y),
                "{a} {b}"
            );
        }
    }
}

#[test]
fn the_groups_typed_back_are_checked_against_the_key_with_the_same_forgiveness() {
    let key = RecoveryKey::parse("ABCDE-FGHJK-MNPQR-STVWX-YZ012-34567-89ABC-DEFGH").unwrap();
    let challenge = Challenge::draw(&mut FakeRandom::new(&[2, 5])).unwrap();
    assert_eq!(challenge.positions(), (3, 6));
    assert!(challenge.verify(&key, "MNPQR", "34567"));
    assert!(challenge.verify(&key, "mnpqr", " 3456 7"));
    assert!(challenge.verify(&key, "mnp-qr", "34567"));
    assert!(
        !challenge.verify(&key, "34567", "MNPQR"),
        "the order is the one asked"
    );
    assert!(!challenge.verify(&key, "MNPQR", "34568"));
    assert!(!challenge.verify(&key, "MNPQX", "34567"));
    assert!(!challenge.verify(&key, "MNPQR", ""));
    assert!(!challenge.verify(&key, "", "34567"));
    assert!(!challenge.verify(&key, "MNPQ", "34567"), "too short");
    assert!(!challenge.verify(&key, "MNPQRS", "34567"), "too long");
    assert!(
        !challenge.verify(&key, "MNPQU", "34567"),
        "not in the alphabet"
    );
    assert!(
        !challenge.verify(&key, "ABCDE", "FGHJK"),
        "other groups of the same key"
    );
}
