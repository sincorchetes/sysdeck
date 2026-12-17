use super::*;
use crate::crypto::tests::LIGHT;
use crate::entry::{self, Kind};

fn vault() -> Vault {
    Vault::create(SlotKind::Own, b"hunter2 hunter2", LIGHT).unwrap()
}

fn with_entry() -> (Vault, String) {
    let mut vault = vault();
    let mut entry = Entry::new(Kind::Password, "example", "s3cret");
    entry.attributes.insert("user".into(), "ana".into());
    let id = vault.add(entry, 100).unwrap();
    (vault, id)
}

#[test]
fn a_vault_comes_back_from_its_bytes() {
    let (vault, id) = with_entry();
    let (back, kind) = Vault::open(&vault.to_bytes().unwrap(), b"hunter2 hunter2").unwrap();
    assert_eq!(kind, SlotKind::Own);
    assert_eq!(back.entries(), vault.entries());
    assert_eq!(back.get(&id).unwrap().secret.as_str(), "s3cret");
}

#[test]
fn the_wrong_password_opens_nothing() {
    let bytes = vault().to_bytes().unwrap();
    assert_eq!(Vault::open(&bytes, b"nope").unwrap_err(), Error::Password);
}

#[test]
fn each_save_has_a_new_nonce_and_so_new_bytes() {
    let vault = vault();
    assert_ne!(vault.to_bytes().unwrap(), vault.to_bytes().unwrap());
}

#[test]
fn the_text_of_the_secret_is_not_in_the_file() {
    let (vault, _) = with_entry();
    let bytes = vault.to_bytes().unwrap();
    assert!(!bytes.windows(6).any(|w| w == b"s3cret"));
    assert!(!bytes.windows(7).any(|w| w == b"example"));
}

#[test]
fn any_change_of_any_byte_is_refused() {
    let (vault, _) = with_entry();
    let bytes = vault.to_bytes().unwrap();
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0x01;
        assert!(
            Vault::open(&changed, b"hunter2 hunter2").is_err(),
            "byte {at} was not protected"
        );
    }
}

#[test]
fn a_file_that_is_cut_short_is_refused_at_every_length() {
    let (vault, _) = with_entry();
    let bytes = vault.to_bytes().unwrap();
    for len in 0..bytes.len() {
        assert_eq!(
            Vault::open(&bytes[..len], b"hunter2 hunter2").unwrap_err(),
            Error::Format,
            "{len}"
        );
    }
}

#[test]
fn bytes_added_at_the_end_are_refused() {
    let mut bytes = vault().to_bytes().unwrap();
    bytes.push(0);
    assert_eq!(
        Vault::open(&bytes, b"hunter2 hunter2").unwrap_err(),
        Error::Format
    );
}

#[test]
fn a_file_bigger_than_the_limit_is_refused_without_reading_it() {
    let big = vec![0_u8; MAX_FILE + 1];
    assert_eq!(Vault::open(&big, b"x").unwrap_err(), Error::Format);
}

#[test]
fn zero_slots_or_too_many_are_refused() {
    let mut bytes = vault().to_bytes().unwrap();
    for count in [0_u8, u8::try_from(MAX_SLOTS).unwrap() + 1, 255] {
        bytes[10] = count;
        assert_eq!(
            Vault::open(&bytes, b"hunter2 hunter2").unwrap_err(),
            Error::Format
        );
    }
}

#[test]
fn another_version_is_refused() {
    let mut bytes = vault().to_bytes().unwrap();
    bytes[8] = 2;
    assert_eq!(
        Vault::open(&bytes, b"hunter2 hunter2").unwrap_err(),
        Error::Format
    );
}

#[test]
fn two_slots_open_the_same_vault() {
    let (mut vault, id) = with_entry();
    vault
        .set_slot(SlotKind::Login, b"login password", LIGHT)
        .unwrap();
    let bytes = vault.to_bytes().unwrap();
    let (by_login, kind) = Vault::open(&bytes, b"login password").unwrap();
    assert_eq!(kind, SlotKind::Login);
    assert!(by_login.get(&id).is_some());
    assert!(Vault::open(&bytes, b"hunter2 hunter2").is_ok());
}

#[test]
fn setting_a_slot_of_a_kind_replaces_it() {
    let mut vault = vault();
    vault
        .set_slot(SlotKind::Own, b"a new password", LIGHT)
        .unwrap();
    assert_eq!(vault.slot_kinds(), [SlotKind::Own]);
    let bytes = vault.to_bytes().unwrap();
    assert!(Vault::open(&bytes, b"hunter2 hunter2").is_err());
    assert!(Vault::open(&bytes, b"a new password").is_ok());
}

#[test]
fn the_last_slot_stays() {
    let mut vault = vault();
    assert_eq!(
        vault.remove_slot(SlotKind::Own).unwrap_err(),
        Error::LastSlot
    );
    assert_eq!(
        vault.remove_slot(SlotKind::Login).unwrap_err(),
        Error::Missing
    );
}

#[test]
fn a_removed_slot_no_longer_opens() {
    let mut vault = vault();
    vault
        .set_slot(SlotKind::Recovery, b"recovery words here", LIGHT)
        .unwrap();
    vault.remove_slot(SlotKind::Recovery).unwrap();
    let bytes = vault.to_bytes().unwrap();
    assert!(Vault::open(&bytes, b"recovery words here").is_err());
}

#[test]
fn add_gives_an_id_and_the_times() {
    let (vault, id) = with_entry();
    let entry = vault.get(&id).unwrap();
    assert!(entry::is_id(&id));
    assert_eq!((entry.created, entry.changed), (100, 100));
}

#[test]
fn update_keeps_when_it_was_made_and_says_when_it_changed() {
    let (mut vault, id) = with_entry();
    let mut entry = vault.get(&id).unwrap().clone();
    entry.name = "renamed".into();
    vault.update(entry, 200).unwrap();
    let held = vault.get(&id).unwrap();
    assert_eq!(
        (held.name.as_str(), held.created, held.changed),
        ("renamed", 100, 200)
    );
}

#[test]
fn update_and_remove_of_what_is_not_there_say_so() {
    let (mut vault, _) = with_entry();
    let mut ghost = Entry::new(Kind::Secret, "ghost", "x");
    ghost.id = "0".repeat(32);
    assert_eq!(vault.update(ghost, 1).unwrap_err(), Error::Missing);
    assert_eq!(vault.remove(&"0".repeat(32)).unwrap_err(), Error::Missing);
}

#[test]
fn remove_takes_the_entry_out() {
    let (mut vault, id) = with_entry();
    vault.remove(&id).unwrap();
    assert!(vault.entries().is_empty());
}

#[test]
fn an_entry_outside_the_limits_is_not_added() {
    let mut vault = vault();
    let entry = Entry::new(Kind::Secret, "", "x");
    assert_eq!(
        vault.add(entry, 1).unwrap_err(),
        Error::Invalid(Invalid::Name)
    );
}

#[test]
fn the_vault_is_full_at_the_most_entries() {
    let mut vault = vault();
    for _ in 0..MAX_ENTRIES {
        vault.add(Entry::new(Kind::Secret, "n", "x"), 1).unwrap();
    }
    assert_eq!(
        vault
            .add(Entry::new(Kind::Secret, "n", "x"), 1)
            .unwrap_err(),
        Error::Full
    );
}

#[test]
fn a_body_with_a_repeated_id_is_refused() {
    let (vault, _) = with_entry();
    let twice = [vault.entries()[0].clone(), vault.entries()[0].clone()];
    let bytes = format::join(&vault.master, &vault.slots, &twice, &[1; NONCE_LEN]).unwrap();
    assert_eq!(
        Vault::open(&bytes, b"hunter2 hunter2").unwrap_err(),
        Error::Format
    );
}

#[test]
fn a_body_with_an_entry_outside_the_limits_is_refused() {
    let (vault, _) = with_entry();
    let mut bad = vault.entries()[0].clone();
    bad.name.clear();
    let bytes = format::join(&vault.master, &vault.slots, &[bad], &[1; NONCE_LEN]).unwrap();
    assert_eq!(
        Vault::open(&bytes, b"hunter2 hunter2").unwrap_err(),
        Error::Format
    );
}

#[test]
fn a_body_that_is_not_a_list_of_entries_is_refused() {
    let vault = vault();
    let aad = &vault.to_bytes().unwrap()[..11 + slot::SIZE];
    let sealed = crypto::seal(&vault.master, &[2; NONCE_LEN], aad, b"{\"a\":1}").unwrap();
    let mut bytes = aad.to_vec();
    bytes.extend_from_slice(&[2; NONCE_LEN]);
    bytes.extend_from_slice(&u32::try_from(sealed.len()).unwrap().to_le_bytes());
    bytes.extend_from_slice(&sealed);
    assert_eq!(
        Vault::open(&bytes, b"hunter2 hunter2").unwrap_err(),
        Error::Format
    );
}

#[test]
fn debug_says_how_many_and_nothing_else() {
    let (vault, _) = with_entry();
    let shown = format!("{vault:?}");
    assert!(!shown.contains("s3cret") && !shown.contains("example"));
}

#[test]
fn replacing_one_slot_leaves_the_others() {
    let mut vault = vault();
    vault
        .set_slot(SlotKind::Login, b"login one", LIGHT)
        .unwrap();
    vault
        .set_slot(SlotKind::Recovery, b"recovery words", LIGHT)
        .unwrap();
    vault
        .set_slot(SlotKind::Login, b"login two", LIGHT)
        .unwrap();
    assert_eq!(
        vault.slot_kinds(),
        [SlotKind::Own, SlotKind::Login, SlotKind::Recovery]
    );
    let bytes = vault.to_bytes().unwrap();
    assert!(Vault::open(&bytes, b"login one").is_err());
    for password in [&b"login two"[..], b"recovery words", b"hunter2 hunter2"] {
        assert!(Vault::open(&bytes, password).is_ok());
    }
}

#[test]
fn debug_names_the_counts() {
    assert_eq!(format!("{:?}", vault()), "Vault { slots: 1, entries: 0 }");
}
