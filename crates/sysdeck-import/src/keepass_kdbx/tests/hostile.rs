//! Headers that ask the key derivation for more than a file should: each is refused before
//! anything is derived (the tests would take hours otherwise), with no password given.

use super::{PASSWORD_ONLY, v3::header_with_rounds};
use crate::{Credentials, Error, keepass_kdbx::header::*};
use sysdeck_vault::limits::MAX_MEMORY_KIB;

const ARGON2D: [u8; 16] = [
    0xEF, 0x63, 0x6D, 0xDF, 0x8C, 0x29, 0x44, 0x4B, 0x91, 0xF7, 0xA9, 0xA4, 0x03, 0xE3, 0x0A, 0x0C,
];
const ARGON2ID: [u8; 16] = [
    0x9E, 0x29, 0x8B, 0x19, 0x56, 0xDB, 0x47, 0x73, 0xB2, 0x3D, 0xFC, 0x3E, 0xC6, 0xF0, 0xA1, 0xE6,
];
const AES_V4: [u8; 16] = [
    0xC9, 0xD9, 0xF3, 0x9A, 0x62, 0x8A, 0x44, 0x60, 0xBF, 0x74, 0x0D, 0x08, 0xC1, 0x8A, 0x4F, 0xEA,
];

fn item(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend(u32::try_from(name.len()).unwrap().to_le_bytes());
    out.extend(name.as_bytes());
    out.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
    out.extend(value);
    out
}

/// A KDBX 4 header whose only field is a key derivation with these numbers.
fn v4(uuid: [u8; 16], memory: u64, passes: u64, lanes: u32) -> Vec<u8> {
    let mut dictionary = vec![0, 1];
    dictionary.extend(item(0x42, "$UUID", &uuid));
    dictionary.extend(item(0x05, "M", &memory.to_le_bytes()));
    dictionary.extend(item(0x05, "I", &passes.to_le_bytes()));
    dictionary.extend(item(0x04, "P", &lanes.to_le_bytes()));
    dictionary.push(0);
    wrap_v4(&dictionary)
}

fn wrap_v4(dictionary: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend([0, 0, 4, 0, 11]);
    out.extend(u32::try_from(dictionary.len()).unwrap().to_le_bytes());
    out.extend(dictionary);
    out.extend([0, 4, 0, 0, 0, 13, 10, 13, 10]);
    out
}

const MIB: u64 = 1024 * 1024;

fn refused(bytes: &[u8], what: &str) {
    match check(bytes) {
        Err(Error::Malformed(why)) => assert!(why.contains(what), "{why}"),
        other => panic!("not refused for {what}: {other:?}"),
    }
}

#[test]
fn the_bounds_are_what_the_design_says() {
    assert_eq!(MAX_AES_ROUNDS, 1_000_000_000);
    assert_eq!(MAX_PASSES, 100);
    assert_eq!(MAX_WORK_MIB_PASSES, 4096);
    assert_eq!(MAX_LANES, 32);
}

#[test]
fn argon2_inside_the_bounds_is_taken_and_every_edge_is_in() {
    for uuid in [ARGON2D, ARGON2ID] {
        assert!(check(&v4(uuid, 64 * MIB, 3, 2)).is_ok());
        assert!(check(&v4(uuid, u64::from(MAX_MEMORY_KIB) * 1024, 10, 4)).is_ok());
        assert!(check(&v4(uuid, 64 * MIB, 3, 32)).is_ok());
        assert!(check(&v4(uuid, 2 * MIB, MAX_PASSES, 1)).is_ok());
        assert!(check(&v4(uuid, 40 * MIB, MAX_PASSES, 1)).is_ok());
        assert!(check(&v4(uuid, 1024, MAX_PASSES, 1)).is_ok());
    }
}

#[test]
fn argon2_that_asks_for_too_much_is_refused_in_every_way() {
    for uuid in [ARGON2D, ARGON2ID] {
        refused(
            &v4(uuid, (u64::from(MAX_MEMORY_KIB) + 1) * 1024, 3, 1),
            "memory",
        );
        refused(&v4(uuid, 1 << 42, 3, 1), "memory");
        refused(&v4(uuid, 64 * MIB, MAX_PASSES + 1, 1), "passes");
        refused(&v4(uuid, 64 * MIB, u64::MAX, 1), "passes");
        refused(&v4(uuid, 64 * MIB, 3, 33), "lanes");
        refused(&v4(uuid, 64 * MIB, 3, u32::MAX), "lanes");
        refused(&v4(uuid, 256 * MIB, 17, 1), "memory times passes");
        refused(&v4(uuid, 64 * MIB, 65, 1), "memory times passes");
    }
}

#[test]
fn the_memory_that_the_derivation_takes_is_told_in_kib() {
    assert_eq!(
        check(&v4(ARGON2D, 64 * MIB, 3, 2)).unwrap().memory_kib,
        65_536
    );
    assert_eq!(
        check(&v4(ARGON2ID, 3 * MIB, 3, 2)).unwrap().memory_kib,
        3072
    );
    assert_eq!(
        check(&header_with_rounds(5)).unwrap(),
        Derivation::default()
    );
}

#[test]
fn the_lanes_are_told_and_a_heavy_file_is_one_above_the_usual_profile() {
    let derivation = |memory, lanes| check(&v4(ARGON2ID, memory, 1, lanes)).unwrap();
    assert_eq!(derivation(MIB, 5).lanes, 5);
    assert!(!derivation(HEAVY_MEMORY_KIB * 1024, 8).is_heavy());
    assert!(derivation(HEAVY_MEMORY_KIB * 1024 + 1024, 1).is_heavy());
    assert!(derivation(MIB, 9).is_heavy());
    assert!(!Derivation::default().is_heavy());
    assert!(!derivation(128 * MIB, 1).is_heavy(), "128 MiB is the line");
    assert!(derivation(129 * MIB, 1).is_heavy());
    assert_eq!((HEAVY_MEMORY_KIB, HEAVY_LANES), (131_072, 8));
}

#[test]
fn the_public_reader_of_the_header_needs_no_password() {
    let cost = crate::kdbx_derivation(&v4(ARGON2D, 64 * MIB, 3, 2)).unwrap();
    assert_eq!((cost.memory_kib, cost.lanes), (65_536, 2));
    assert_eq!(
        crate::kdbx_derivation(b"not a kdbx").unwrap_err(),
        Error::NotRecognised
    );
}

#[test]
fn argon2_work_is_the_product_and_at_most_the_bound() {
    assert!(check(&v4(ARGON2D, 256 * MIB, 16, 1)).is_ok());
    assert!(check(&v4(ARGON2D, 64 * MIB, 64, 1)).is_ok());
    refused(&v4(ARGON2D, 64 * MIB, 65, 1), "memory times passes");
}

#[test]
fn argon2_without_its_numbers_is_an_error() {
    for missing in ["M", "I", "P"] {
        let mut dictionary = vec![0, 1];
        dictionary.extend(item(0x42, "$UUID", &ARGON2D));
        for (name, kind, value) in [("M", 5u8, 8usize), ("I", 5, 8), ("P", 4, 4)] {
            if name != missing {
                dictionary.extend(item(kind, name, &vec![1; value]));
            }
        }
        dictionary.push(0);
        assert!(
            matches!(check(&wrap_v4(&dictionary)), Err(Error::Malformed(_))),
            "{missing}"
        );
    }
}

#[test]
fn aes_rounds_are_bounded_in_both_versions() {
    assert!(check(&header_with_rounds(MAX_AES_ROUNDS)).is_ok());
    assert!(check(&header_with_rounds(0)).is_ok());
    refused(&header_with_rounds(MAX_AES_ROUNDS + 1), "rounds");
    refused(&header_with_rounds(u64::MAX), "rounds");
    let aes_v4 = |rounds: u64| {
        let mut dictionary = vec![0, 1];
        dictionary.extend(item(0x42, "$UUID", &AES_V4));
        dictionary.extend(item(0x05, "R", &rounds.to_le_bytes()));
        dictionary.push(0);
        wrap_v4(&dictionary)
    };
    assert!(check(&aes_v4(MAX_AES_ROUNDS)).is_ok());
    refused(&aes_v4(MAX_AES_ROUNDS + 1), "rounds");
    refused(&aes_v4(u64::MAX), "rounds");
}

#[test]
fn a_key_derivation_that_is_not_known_or_not_a_dictionary_is_refused() {
    let mut unknown = vec![0, 1];
    unknown.extend(item(0x42, "$UUID", &[9; 16]));
    unknown.push(0);
    refused(&wrap_v4(&unknown), "not one that is known");
    refused(&wrap_v4(&[0, 2, 0]), "dictionary");
    let mut no_uuid = vec![0, 1];
    no_uuid.extend(item(0x05, "R", &1u64.to_le_bytes()));
    no_uuid.push(0);
    assert!(
        check(&wrap_v4(&no_uuid)).is_ok(),
        "the crate will say what it is"
    );
}

#[test]
fn numbers_of_a_size_that_does_not_exist_are_an_error() {
    let mut dictionary = vec![0, 1];
    dictionary.extend(item(0x42, "$UUID", &ARGON2D));
    dictionary.extend(item(0x05, "M", &[1, 2, 3]));
    dictionary.push(0);
    refused(&wrap_v4(&dictionary), "number");
}

#[test]
fn a_header_that_ends_early_or_never_ends_is_an_error_and_never_a_panic() {
    let whole = v4(ARGON2D, 64 * MIB, 3, 2);
    for cut in 0..whole.len() {
        assert!(
            matches!(check(&whole[..cut]), Err(Error::Malformed(_))),
            "cut at {cut}"
        );
    }
    let mut lies = MAGIC.to_vec();
    lies.extend([0, 0, 4, 0, 11, 0xFF, 0xFF, 0xFF, 0xFF]);
    assert!(matches!(check(&lies), Err(Error::Malformed(_))));
    let mut endless = MAGIC.to_vec();
    endless.extend([0, 0, 4, 0]);
    for _ in 0..200 {
        endless.extend([1, 0, 0, 0, 0]);
    }
    refused(&endless, "fields of the header");
    let mut v3_endless = MAGIC.to_vec();
    v3_endless.extend([1, 0, 3, 0]);
    for _ in 0..200 {
        v3_endless.extend([1, 0, 0]);
    }
    refused(&v3_endless, "fields of the header");
}

#[test]
fn a_dictionary_with_too_many_entries_is_an_error() {
    let mut dictionary = vec![0, 1];
    for _ in 0..70 {
        dictionary.extend(item(0x01, "x", &[0]));
    }
    dictionary.push(0);
    refused(&wrap_v4(&dictionary), "entries of the key derivation");
}

#[test]
fn versions_other_than_3_and_4_are_not_read() {
    for major in [0u8, 1, 2, 5, 255] {
        let mut file = MAGIC.to_vec();
        file.extend([0, 0, major, 0, 0, 0, 0]);
        refused(&file, "version");
    }
}

#[test]
fn a_rounds_field_that_is_not_a_number_is_an_error() {
    let mut file = MAGIC.to_vec();
    file.extend([1, 0, 3, 0, 6, 3, 0, 1, 2, 3, 0, 0, 0]);
    assert!(matches!(check(&file), Err(Error::Malformed(_))));
}

#[test]
fn a_real_file_asking_for_too_many_rounds_is_refused_without_a_password() {
    let marker = [6, 8, 0];
    let at = PASSWORD_ONLY
        .windows(marker.len())
        .position(|w| w == marker)
        .unwrap()
        + marker.len();
    let mut hostile = PASSWORD_ONLY.to_vec();
    hostile[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    let error = crate::read_with(&hostile, None, &Credentials::default()).unwrap_err();
    assert!(
        matches!(&error, Error::Malformed(why) if why.contains("rounds")),
        "{error:?}"
    );
    let with_password =
        crate::read_with(&hostile, None, &Credentials::with_password("x")).unwrap_err();
    assert_eq!(with_password, error);
}
