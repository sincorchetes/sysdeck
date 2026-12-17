//! The file that is written is read back by the importer of this same repository, which reads
//! what KeePass and KeePassXC write: what goes in is what comes out.

use std::collections::BTreeMap;

use sysdeck_import::{Credentials, Format, read_with};
use zeroize::Zeroizing;

use super::*;

const CHEAP: Cost = Cost {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

fn record(kind: &str, name: &str, secret: &str, attributes: &[(&str, &str)]) -> Record {
    Record {
        kind: kind.into(),
        name: name.into(),
        attributes: attributes
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect::<BTreeMap<_, _>>(),
        secret: Zeroizing::new(secret.into()),
        notes: Zeroizing::new(String::new()),
    }
}

fn back(bytes: &[u8], password: &str) -> sysdeck_import::Imported {
    read_with(bytes, None, &Credentials::with_password(password)).unwrap()
}

#[test]
fn what_is_written_is_what_is_read_back() {
    let mut mail = record(
        "password",
        "Mail",
        "hunter2",
        &[
            ("user", "ana"),
            ("url", "https://mail.example"),
            ("folder", "Work"),
        ],
    );
    mail.notes = Zeroizing::new("a\nnote".into());
    let records = [
        mail,
        record("secret", "Wifi", "the code", &[]),
        record("password", "Bank", "p4ss", &[("folder", "Work")]),
    ];
    let bytes = kdbx(&records, "the file password", CHEAP).unwrap();
    let imported = back(&bytes, "the file password");
    assert_eq!(imported.format, Format::KeePassKdbx);
    assert_eq!(imported.entries.len(), 3);
    let get = |name: &str| imported.entries.iter().find(|e| e.name == name).unwrap();
    let mail = get("Mail");
    assert_eq!(mail.secret.as_str(), "hunter2");
    assert_eq!(mail.attributes["user"], "ana");
    assert_eq!(mail.attributes["url"], "https://mail.example");
    assert_eq!(mail.attributes["folder"], "Work");
    assert_eq!(mail.notes.as_str(), "a\nnote");
    assert_eq!(get("Bank").attributes["folder"], "Work");
    assert_eq!(get("Wifi").secret.as_str(), "the code");
    assert!(!get("Wifi").attributes.contains_key("folder"));
}

#[test]
fn a_one_time_code_comes_back_as_a_code() {
    let records = [
        record("totp", "Mail (code)", "JBSWY3DPEHPK3PXP", &[]),
        record(
            "totp",
            "Bank (code)",
            "otpauth://totp/Bank?secret=JBSWY3DPEHPK3PXP&issuer=Bank",
            &[],
        ),
    ];
    let bytes = kdbx(&records, "pw", CHEAP).unwrap();
    let imported = back(&bytes, "pw");
    let codes: Vec<_> = imported
        .entries
        .iter()
        .filter(|e| e.kind == sysdeck_vault::Kind::Totp)
        .collect();
    assert_eq!(codes.len(), 2, "{:?}", imported.entries);
    assert!(
        codes
            .iter()
            .all(|e| e.secret.to_ascii_lowercase().starts_with("otpauth://totp/"))
    );
    assert!(codes.iter().all(|e| e.secret.contains("JBSWY3DPEHPK3PXP")));
}

#[test]
fn the_entries_of_the_agent_are_not_exported() {
    let records = [
        record("password", "Mail", "x", &[]),
        record("network", "Wifi of the office", "psk", &[("uuid", "u")]),
    ];
    let imported = back(&kdbx(&records, "pw", CHEAP).unwrap(), "pw");
    assert_eq!(imported.entries.len(), 1);
}

#[test]
fn only_the_password_opens_it_and_there_is_always_one() {
    let bytes = kdbx(&[record("password", "A", "x", &[])], "right", CHEAP).unwrap();
    let wrong = read_with(&bytes, None, &Credentials::with_password("wrong"));
    assert_eq!(wrong.unwrap_err(), sysdeck_import::Error::WrongPassword);
    assert_eq!(kdbx(&[], "", CHEAP).unwrap_err(), Error::NoPassword);
}

#[test]
fn nothing_readable_is_in_the_file_and_the_cost_is_argon2id() {
    let bytes = kdbx(
        &[record("password", "VisibleName", "VisibleSecret", &[])],
        "pw",
        CHEAP,
    )
    .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("VisibleName") && !text.contains("VisibleSecret"));
    assert_eq!(&bytes[..4], &[0x03, 0xD9, 0xA2, 0x9A]);
    assert_eq!(
        Cost::default(),
        Cost {
            memory_kib: 131_072,
            passes: 4,
            lanes: 2
        }
    );
}

#[test]
fn more_entries_than_a_vault_holds_are_refused() {
    let many: Vec<Record> = (0..4097)
        .map(|n| record("password", &n.to_string(), "x", &[]))
        .collect();
    assert_eq!(kdbx(&many, "pw", CHEAP).unwrap_err(), Error::TooMany(4097));
    let fits: Vec<Record> = (0..4096)
        .map(|n| record("password", &n.to_string(), "x", &[]))
        .collect();
    assert_eq!(
        back(&kdbx(&fits, "pw", CHEAP).unwrap(), "pw").entries.len(),
        4096
    );
}

#[test]
fn what_is_shown_of_a_record_is_never_what_it_holds() {
    let shown = format!("{:?}", record("password", "Mail", "hunter2", &[]));
    assert!(
        shown.contains("Mail") && !shown.contains("hunter2"),
        "{shown}"
    );
}

#[test]
fn the_errors_say_what_they_are() {
    assert_eq!(
        Error::NoPassword.to_string(),
        "a password is needed to protect the file"
    );
    assert_eq!(
        Error::TooMany(5000).to_string(),
        "5000 entries are too many"
    );
    assert_eq!(
        Error::Failed("x".into()).to_string(),
        "the file could not be made: x"
    );
}

#[test]
fn the_file_is_protected_as_the_design_says() {
    use keepass::{
        Database, DatabaseKey,
        config::{CompressionConfig, InnerCipherConfig, KdfConfig, OuterCipherConfig},
    };
    let cost = Cost {
        memory_kib: 64,
        passes: 2,
        lanes: 3,
    };
    let bytes = kdbx(&[record("password", "A", "x", &[])], "pw", cost).unwrap();
    let database = Database::parse(&bytes, DatabaseKey::new().with_password("pw")).unwrap();
    let config = &database.config;
    assert_eq!(config.outer_cipher_config, OuterCipherConfig::AES256);
    assert_eq!(config.inner_cipher_config, InnerCipherConfig::ChaCha20);
    assert_eq!(config.compression_config, CompressionConfig::GZip);
    assert!(
        matches!(
            config.kdf_config,
            KdfConfig::Argon2id {
                iterations: 2,
                memory: 65536,
                parallelism: 3,
                ..
            }
        ),
        "{:?}",
        config.kdf_config
    );
}
