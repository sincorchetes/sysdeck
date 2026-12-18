//! A KDBX file that asks more of the machine than the usual profile is asked about first.

use super::*;

const MAGIC: [u8; 8] = [0x03, 0xD9, 0xA2, 0x9A, 0x67, 0xFB, 0x4B, 0xB5];
const ARGON2ID: [u8; 16] = [
    0x9E, 0x29, 0x8B, 0x19, 0x56, 0xDB, 0x47, 0x73, 0xB2, 0x3D, 0xFC, 0x3E, 0xC6, 0xF0, 0xA1, 0xE6,
];

fn item(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend(u32::try_from(name.len()).unwrap().to_le_bytes());
    out.extend(name.as_bytes());
    out.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
    out.extend(value);
    out
}

/// The header of a KDBX 4 file whose only field is an Argon2id derivation with these numbers.
fn header(memory_mib: u64, lanes: u32) -> Vec<u8> {
    let mut dictionary = vec![0, 1];
    dictionary.extend(item(0x42, "$UUID", &ARGON2ID));
    dictionary.extend(item(0x05, "M", &(memory_mib << 20).to_le_bytes()));
    dictionary.extend(item(0x05, "I", &1u64.to_le_bytes()));
    dictionary.extend(item(0x04, "P", &lanes.to_le_bytes()));
    dictionary.push(0);
    let mut out = MAGIC.to_vec();
    out.extend([0, 0, 4, 0, 11]);
    out.extend(u32::try_from(dictionary.len()).unwrap().to_le_bytes());
    out.extend(dictionary);
    out.extend([0, 0, 0, 0, 0]);
    out
}

#[test]
fn a_file_above_the_profile_is_asked_about_with_what_it_takes() {
    assert!(matches!(
        heavy(&header(200, 2), false),
        Err(Refused::Heavy {
            memory_mib: 200,
            lanes: 2
        })
    ));
    assert!(matches!(
        heavy(&header(64, 9), false),
        Err(Refused::Heavy {
            memory_mib: 64,
            lanes: 9
        })
    ));
}

#[test]
fn the_profile_itself_and_what_is_under_it_is_not_asked_about() {
    for (memory, lanes) in [(64, 1), (128, 8), (128, 1), (1, 8)] {
        assert!(
            heavy(&header(memory, lanes), false).is_ok(),
            "{memory} {lanes}"
        );
    }
}

#[test]
fn the_yes_of_the_user_lets_a_heavy_file_through() {
    assert!(heavy(&header(200, 9), true).is_ok());
}

#[test]
fn what_is_not_a_kdbx_or_is_cut_is_not_asked_about() {
    assert!(heavy(b"url,username\n", false).is_ok());
    assert!(heavy(&header(200, 2)[..20], false).is_ok());
}
