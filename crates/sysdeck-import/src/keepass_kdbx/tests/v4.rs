//! KDBX 4 files written by the `keepass` crate itself (the tests turn its `save_kdbx4` on), to go
//! through every cipher and derivation, the one-time codes, the bin and the limits; and KDBX 3
//! files written by hand (`v3.rs`).

use keepass::{
    Database, DatabaseKey,
    config::{CompressionConfig, DatabaseConfig, InnerCipherConfig, KdfConfig, OuterCipherConfig},
    db::{GroupId, fields},
};
use sysdeck_vault::Kind;

use super::{get, open, v3, with_key_file};
use crate::{Credentials, Error, Imported, LeftOut};

const PASSWORD: &str = "a long enough password";

fn key(password: &str) -> DatabaseKey {
    DatabaseKey::new().with_password(password)
}

fn save(database: &Database, key: DatabaseKey) -> Vec<u8> {
    let mut bytes = Vec::new();
    database.save(&mut bytes, key).unwrap();
    bytes
}

/// An empty database whose key derivation costs nothing.
fn quick() -> Database {
    let mut config = DatabaseConfig::default();
    config.kdf_config = KdfConfig::Aes { rounds: 1 };
    Database::with_config(config)
}

fn argon2id_of(config: &KdfConfig) -> KdfConfig {
    match config {
        KdfConfig::Argon2 {
            iterations,
            memory,
            parallelism,
            version,
        } => KdfConfig::Argon2id {
            iterations: *iterations,
            memory: *memory,
            parallelism: *parallelism,
            version: *version,
        },
        other => other.clone(),
    }
}

/// A database with a login in the root, one in `Work/Sub`, one with a code, and a bin.
fn sample(config: DatabaseConfig) -> Database {
    let mut database = Database::with_config(config);
    let mut root = database.root_mut();
    let mut login = root.add_entry();
    login.set_unprotected(fields::TITLE, "Root login");
    login.set_unprotected(fields::USERNAME, "ana");
    login.set_protected(fields::PASSWORD, "hunter2");
    let mut work = root.add_group();
    work.name = "Work".into();
    let mut sub = work.add_group();
    sub.name = "Sub".into();
    let mut deep = sub.add_entry();
    deep.set_unprotected(fields::TITLE, "Deep login");
    deep.set_protected(fields::PASSWORD, "p");
    deep.set_unprotected(fields::URL, "https://deep.example");
    deep.set_unprotected(fields::NOTES, "a\r\nb");
    let mut coded = work.add_entry();
    coded.set_unprotected(fields::TITLE, "Coded");
    coded.set_protected(fields::PASSWORD, "q");
    coded.set_protected(fields::OTP, "otpauth://totp/Coded?secret=JBSWY3DPEHPK3PXP");
    let mut bin = root.add_group();
    bin.name = "Recycle Bin".into();
    let bin_id: GroupId = bin.id();
    bin.add_entry().set_unprotected(fields::TITLE, "Deleted");
    database.meta.recyclebin_uuid = Some(bin_id.uuid());
    database
}

fn check_sample(imported: &Imported) {
    let names: Vec<&str> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(imported.entries.len(), 4, "{names:?}");
    assert_eq!(get(imported, "Root login").secret.as_str(), "hunter2");
    assert!(
        !get(imported, "Root login")
            .attributes
            .contains_key("folder")
    );
    let deep = get(imported, "Deep login");
    assert_eq!(deep.attributes["folder"], "Work/Sub");
    assert_eq!(deep.attributes["url"], "https://deep.example");
    assert_eq!(deep.notes.as_str(), "a\nb");
    assert_eq!(get(imported, "Coded").attributes["folder"], "Work");
    let code = get(imported, "Coded (code)");
    assert_eq!(code.kind, Kind::Totp);
    assert_eq!(
        code.secret.as_str(),
        "otpauth://totp/Coded?secret=JBSWY3DPEHPK3PXP"
    );
    assert_eq!(imported.left_out, LeftOut::default());
}

#[test]
fn every_cipher_derivation_and_compression_is_read_and_the_bin_is_left_out() {
    let base = DatabaseConfig::default();
    let argon2id = argon2id_of(&base.kdf_config);
    let derivations = [
        base.kdf_config.clone(),
        argon2id,
        KdfConfig::Aes { rounds: 10 },
    ];
    for outer in [
        OuterCipherConfig::AES256,
        OuterCipherConfig::Twofish,
        OuterCipherConfig::ChaCha20,
    ] {
        for (n, kdf) in derivations.iter().enumerate() {
            let inner = &[
                InnerCipherConfig::ChaCha20,
                InnerCipherConfig::Salsa20,
                InnerCipherConfig::Plain,
            ][n];
            let compression = if n == 1 {
                CompressionConfig::None
            } else {
                CompressionConfig::GZip
            };
            let mut config = DatabaseConfig::default();
            config.outer_cipher_config = outer.clone();
            config.inner_cipher_config = inner.clone();
            config.compression_config = compression;
            config.kdf_config = kdf.clone();
            let bytes = save(&sample(config), key(PASSWORD));
            let imported = open(&bytes, &Credentials::with_password(PASSWORD))
                .unwrap_or_else(|e| panic!("{outer:?} {kdf:?} {inner:?}: {e}"));
            check_sample(&imported);
        }
    }
}

#[test]
fn a_file_with_a_key_file_and_a_password_written_by_the_crate_opens_with_both_only() {
    let file = b"the bytes of a key file that is not xml".to_vec();
    let both = key(PASSWORD).with_keyfile(&mut file.as_slice()).unwrap();
    let bytes = save(&sample(DatabaseConfig::default()), both);
    check_sample(&open(&bytes, &with_key_file(Some(PASSWORD), &file)).unwrap());
    assert_eq!(
        open(&bytes, &Credentials::with_password(PASSWORD)).unwrap_err(),
        Error::WrongPassword
    );
    assert_eq!(
        open(&bytes, &with_key_file(None, &file)).unwrap_err(),
        Error::WrongPassword
    );
}

#[test]
fn a_database_of_the_most_entries_is_read_and_one_more_is_too_many() {
    let mut database = quick();
    {
        let mut root = database.root_mut();
        for n in 0..4096 {
            root.add_entry()
                .set_unprotected(fields::TITLE, format!("e{n}"));
        }
    }
    let credentials = Credentials::with_password(PASSWORD);
    let bytes = save(&database, key(PASSWORD));
    assert_eq!(open(&bytes, &credentials).unwrap().entries.len(), 4096);
    database
        .root_mut()
        .add_entry()
        .set_unprotected(fields::TITLE, "one more");
    let bytes = save(&database, key(PASSWORD));
    assert_eq!(
        open(&bytes, &credentials).unwrap_err(),
        Error::TooMany(4097)
    );
}

#[test]
fn what_the_vault_cannot_take_is_counted_and_the_rest_is_kept() {
    let mut database = quick();
    let mut root = database.root_mut();
    let mut huge = root.add_entry();
    huge.set_unprotected(fields::TITLE, "Huge");
    huge.set_protected(fields::PASSWORD, "x".repeat(70_000));
    let mut bad_code = root.add_entry();
    bad_code.set_unprotected(fields::TITLE, "Bad code");
    bad_code.set_protected(fields::OTP, "not a secret!");
    root.add_entry().set_unprotected(fields::TITLE, "Fine");
    let bytes = save(&database, key(PASSWORD));
    let imported = open(&bytes, &Credentials::with_password(PASSWORD)).unwrap();
    assert_eq!(
        imported.left_out,
        LeftOut {
            other_types: 0,
            unusable: 2
        }
    );
    let names: Vec<&str> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Bad code", "Fine"]);
}

#[test]
fn groups_nested_too_deep_are_an_error() {
    for (depth, fits) in [(64, true), (65, false), (70, false)] {
        let mut database = quick();
        let mut at = database.root().id();
        for _ in 0..depth {
            at = database.group_mut(at).unwrap().add_group().id();
        }
        let bytes = save(&database, key(PASSWORD));
        let result = open(&bytes, &Credentials::with_password(PASSWORD));
        if fits {
            assert!(result.unwrap().entries.is_empty(), "{depth}");
        } else {
            assert!(
                matches!(result, Err(Error::Malformed(_))),
                "{depth}: {result:?}"
            );
        }
    }
}

fn xml(inside: &str) -> String {
    v3::group("Database", inside)
}

#[test]
fn a_kdbx_3_file_opens_with_a_password_a_key_file_or_both() {
    let body = xml(&(v3::entry("Bank", "carol", "pin", "https://bank.example")
        + &v3::group("Sub", &v3::entry("Inner", "u", "p", ""))));
    let key_file = b"a key file".as_slice();
    let cases = [
        (
            v3::file(&body, Some("pw"), None),
            Credentials::with_password("pw"),
        ),
        (
            v3::file(&body, None, Some(key_file)),
            with_key_file(None, key_file),
        ),
        (
            v3::file(&body, Some("pw"), Some(key_file)),
            with_key_file(Some("pw"), key_file),
        ),
    ];
    for (n, (bytes, credentials)) in cases.iter().enumerate() {
        let imported = open(bytes, credentials).unwrap_or_else(|e| panic!("case {n}: {e}"));
        assert_eq!(imported.entries.len(), 2, "case {n}");
        let bank = get(&imported, "Bank");
        assert_eq!(bank.secret.as_str(), "pin");
        assert_eq!(bank.attributes["user"], "carol");
        assert_eq!(bank.attributes["url"], "https://bank.example");
        assert_eq!(get(&imported, "Inner").attributes["folder"], "Sub");
        assert_eq!(
            open(bytes, &Credentials::with_password("other")).unwrap_err(),
            Error::DecryptOrPaddingFailure
        );
        assert_eq!(
            open(bytes, &Credentials::default()).unwrap_err(),
            Error::NeedsPassword
        );
    }
}

#[test]
fn a_kdbx_3_file_cut_or_changed_is_an_error() {
    let bytes = v3::file(&xml(&v3::entry("A", "u", "p", "")), Some("pw"), None);
    let credentials = Credentials::with_password("pw");
    for cut in [10, 40, 100, bytes.len() - 20, bytes.len() - 1] {
        assert!(open(&bytes[..cut], &credentials).is_err(), "cut at {cut}");
    }
    let mut changed = bytes.clone();
    let last = changed.len() - 5;
    changed[last] ^= 1;
    assert!(open(&changed, &credentials).is_err());
    let mut other_seed = bytes;
    other_seed[60] ^= 1;
    assert!(open(&other_seed, &credentials).is_err());
}
