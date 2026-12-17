use super::*;
use crate::crypto::tests::LIGHT;
use crate::entry::Kind;

const PASSWORD: &[u8] = b"hunter2 hunter2";

/// The file of `slots` and `entries` under `master`, made without the checks of `Vault`.
fn made_of(master: &Key, slots: &[Slot], entries: &[Entry]) -> Vec<u8> {
    format::join(master, slots, entries, &[1; NONCE_LEN]).unwrap()
}

fn vault() -> Vault {
    Vault::create(SlotKind::Own, PASSWORD, LIGHT).unwrap()
}

#[test]
fn eight_slots_are_the_most_a_file_may_have() {
    let vault = vault();
    let slot = vault.slots[0].clone();
    let eight = vec![slot.clone(); MAX_SLOTS];
    assert!(Vault::open(&made_of(&vault.master, &eight, &[]), PASSWORD).is_ok());
    let nine = vec![slot; MAX_SLOTS + 1];
    assert_eq!(
        Vault::open(&made_of(&vault.master, &nine, &[]), PASSWORD).unwrap_err(),
        Error::Format
    );
}

#[test]
fn more_entries_than_the_most_are_refused_and_the_most_are_taken() {
    let vault = vault();
    let mut entry = Entry::new(Kind::Secret, "n", "x");
    let mut many = Vec::new();
    for at in 0..=MAX_ENTRIES {
        entry.id = format!("{at:032x}");
        many.push(entry.clone());
    }
    let over = made_of(&vault.master, &vault.slots, &many);
    assert_eq!(Vault::open(&over, PASSWORD).unwrap_err(), Error::Format);
    many.pop();
    let most = made_of(&vault.master, &vault.slots, &many);
    assert!(Vault::open(&most, PASSWORD).is_ok());
}

#[test]
fn a_vault_that_would_be_bigger_than_a_file_may_be_is_not_made() {
    let mut vault = vault();
    for _ in 0..300 {
        let mut entry = Entry::new(Kind::Secret, "big", "");
        entry.secret = Zeroizing::new("a".repeat(MAX_SECRET));
        vault.add(entry, 1).unwrap();
    }
    assert_eq!(vault.to_bytes().unwrap_err(), Error::Full);
}

#[test]
fn the_kinds_of_the_slots_are_read_from_the_header_with_no_password() {
    let mut vault = vault();
    vault
        .set_slot(SlotKind::Login, b"login password", LIGHT)
        .unwrap();
    let bytes = vault.to_bytes().unwrap();
    assert_eq!(
        Vault::slots_of(&bytes).unwrap(),
        [SlotKind::Own, SlotKind::Login]
    );
    assert_eq!(Vault::slots_of(&bytes[..5]).unwrap_err(), Error::Format);
    assert_eq!(Vault::slots_of(b"").unwrap_err(), Error::Format);
}
