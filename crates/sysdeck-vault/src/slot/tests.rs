use super::*;
use crate::crypto::tests::LIGHT;

fn master() -> Key {
    Zeroizing::new([7_u8; KEY_LEN])
}

fn slot() -> Slot {
    Slot::create(Kind::Own, b"correct horse", &master(), LIGHT).unwrap()
}

#[test]
fn the_password_opens_the_slot_and_gives_the_master_key() {
    assert_eq!(*slot().open(b"correct horse").unwrap(), [7_u8; KEY_LEN]);
}

#[test]
fn another_password_does_not() {
    assert_eq!(slot().open(b"wrong").unwrap_err(), Error::Open);
}

#[test]
fn a_slot_survives_the_file() {
    let slot = slot();
    let back = Slot::decode(&slot.encode()).unwrap();
    assert_eq!(back, slot);
    assert_eq!(*back.open(b"correct horse").unwrap(), [7_u8; KEY_LEN]);
}

#[test]
fn two_slots_of_one_password_differ() {
    assert_ne!(slot().encode(), slot().encode());
}

#[test]
fn every_byte_of_a_slot_is_protected() {
    let bytes = slot().encode();
    for at in 0..SIZE {
        let mut changed = bytes;
        changed[at] ^= 1;
        let opened = Slot::decode(&changed).and_then(|slot| slot.open(b"correct horse"));
        assert!(opened.is_err(), "byte {at} was not protected");
    }
}

#[test]
fn an_unknown_kind_is_refused() {
    let mut bytes = slot().encode();
    bytes[0] = 9;
    assert_eq!(Slot::decode(&bytes).unwrap_err(), Error::Open);
}

#[test]
fn hostile_parameters_are_refused_before_deriving() {
    for (at, value) in [(1, u32::MAX), (5, u32::MAX), (9, u32::MAX), (9, 0), (5, 0)] {
        let mut bytes = slot().encode();
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(Slot::decode(&bytes).unwrap_err(), Error::Params);
    }
}

#[test]
fn the_kind_is_part_of_what_is_signed() {
    let mut bytes = slot().encode();
    bytes[0] = Kind::Login.byte();
    assert!(
        Slot::decode(&bytes)
            .unwrap()
            .open(b"correct horse")
            .is_err()
    );
}

#[test]
fn the_size_is_what_the_design_says() {
    assert_eq!(SIZE, 101);
}

#[test]
fn every_kind_survives_the_file() {
    for kind in [Kind::Login, Kind::Own, Kind::Recovery] {
        let slot = Slot::create(kind, b"pw", &master(), LIGHT).unwrap();
        assert_eq!(Slot::decode(&slot.encode()).unwrap().kind, kind);
    }
}
