//! A file that is wrong, or made to hurt: each one is an error, quickly, and never says the password.

use serde_json::{Value, json};

use super::tests::{PASSWORD, PLAIN, SALT, argon2id, export, keys_for, pbkdf2, read_file, seal};
use super::*;

fn with(member: &str, value: Value) -> Value {
    let mut file = export(PASSWORD, pbkdf2(), PLAIN);
    file[member] = value;
    file
}

fn without(member: &str) -> Value {
    let mut file = export(PASSWORD, pbkdf2(), PLAIN);
    file.as_object_mut().unwrap().remove(member);
    file
}

fn is_malformed(result: Result<(Vec<Entry>, LeftOut), Error>) -> bool {
    matches!(result, Err(Error::Malformed(_)))
}

#[test]
fn no_password_and_an_empty_one_say_that_one_is_needed() {
    let text = export(PASSWORD, pbkdf2(), PLAIN).to_string();
    for credentials in [Credentials::default(), Credentials::with_password("")] {
        assert_eq!(read(&text, &credentials).unwrap_err(), Error::NeedsPassword);
    }
}

#[test]
fn a_wrong_password_is_told_apart_for_both_kdfs() {
    for kdf in [pbkdf2, argon2id] {
        let file = export(PASSWORD, kdf(), PLAIN);
        assert_eq!(
            read_file(&file, "Correct horse").unwrap_err(),
            Error::WrongPassword
        );
    }
}

#[test]
fn a_file_that_is_not_encrypted_is_not_this_format() {
    let file = with("encrypted", json!(false));
    assert_eq!(
        read_file(&file, PASSWORD).unwrap_err(),
        Error::NotRecognised
    );
    assert!(is_malformed(read(
        "{not json",
        &Credentials::with_password("x")
    )));
}

#[test]
fn a_changed_validation_is_a_wrong_password_and_a_changed_data_is_not_authentic() {
    let tamper = |text: &Value| {
        let mut bytes = text.as_str().unwrap().as_bytes().to_vec();
        let at = bytes.iter().position(|b| *b == b'|').unwrap() + 2;
        bytes[at] = if bytes[at] == b'A' { b'B' } else { b'A' };
        json!(String::from_utf8(bytes).unwrap())
    };
    let file = export(PASSWORD, pbkdf2(), PLAIN);
    let file_validation = with(
        "encKeyValidation_DO_NOT_EDIT",
        tamper(&file["encKeyValidation_DO_NOT_EDIT"]),
    );
    assert_eq!(
        read_file(&file_validation, PASSWORD).unwrap_err(),
        Error::WrongPassword
    );
    let file_data = with("data", tamper(&file["data"]));
    assert!(is_malformed(read_file(&file_data, PASSWORD)));
}

/// With a plaintext of two blocks, a change in the iv or the first block would decrypt
/// without complaint: only the mac, checked first, refuses it.
#[test]
fn a_change_in_the_iv_the_ciphertext_or_the_mac_is_refused_before_anything_is_decrypted() {
    let (kdf, _) = pbkdf2();
    let keys = keys_for(PASSWORD, SALT, &kdf);
    let text = seal(&keys, [9; 16], &[b'x'; 40]);
    assert!(EncString::parse(&text).unwrap().open(&keys).is_some());
    for part in 0..3 {
        let mut tampered = EncString::parse(&text).unwrap();
        match part {
            0 => tampered.iv[0] ^= 1,
            1 => tampered.ciphertext[0] ^= 1,
            _ => tampered.mac[31] ^= 1,
        }
        assert!(tampered.open(&keys).is_none(), "part {part}");
    }
}

#[test]
fn a_good_mac_over_a_bad_padding_is_refused() {
    let (kdf, _) = pbkdf2();
    let keys = keys_for(PASSWORD, SALT, &kdf);
    let mut string = EncString::parse(&seal(&keys, [9; 16], b"x")).unwrap();
    string.ciphertext = vec![0; 16];
    let mut mac = Hmac::<Sha256>::new_from_slice(keys.authenticate.as_ref()).unwrap();
    mac.update(&string.iv);
    mac.update(&string.ciphertext);
    string.mac = mac.finalize().into_bytes().into();
    assert!(string.open(&keys).is_none());
}

#[test]
fn the_strings_are_checked_piece_by_piece() {
    let (kdf, _) = pbkdf2();
    let good = seal(&keys_for(PASSWORD, SALT, &kdf), [9; 16], b"x");
    let parts: Vec<&str> = good.strip_prefix("2.").unwrap().split('|').collect();
    let (iv, ct, mac) = (parts[0], parts[1], parts[2]);
    let bad = [
        format!("0.{iv}|{ct}|{mac}"),
        format!("4.{iv}|{ct}|{mac}"),
        format!("{iv}|{ct}|{mac}"),
        format!("2.{iv}|{ct}"),
        format!("2.{iv}|{ct}|{mac}|{mac}"),
        format!("2.{}|{ct}|{mac}", &iv[..iv.len() - 3]),
        format!("2.{iv}|{}|{mac}", &ct[..ct.len() - 1]),
        format!("2.{iv}|{ct}|{}", &mac[..mac.len() - 2]),
        format!("2.{iv}|{}|{mac}", STANDARD.encode([0_u8; 17])),
        format!("2.{iv}||{mac}"),
        format!("2.{}|{ct}|{mac}", STANDARD.encode([0_u8; 15])),
        format!("2.{iv}|{ct}|{}", STANDARD.encode([0_u8; 31])),
        format!("2.{iv}|{ct}|{}", STANDARD.encode([0_u8; 33])),
        String::new(),
    ];
    assert!(EncString::parse(&good).is_some());
    for text in bad {
        assert!(EncString::parse(&text).is_none(), "{text}");
        assert!(
            is_malformed(read_file(&with("data", json!(text)), PASSWORD)),
            "{text}"
        );
    }
}

#[test]
fn what_the_file_lacks_is_an_error() {
    for member in [
        "encKeyValidation_DO_NOT_EDIT",
        "data",
        "salt",
        "kdfType",
        "kdfIterations",
    ] {
        assert!(
            is_malformed(read_file(&without(member), PASSWORD)),
            "{member}"
        );
    }
    for salt in [json!(""), json!("x".repeat(257)), json!(7)] {
        assert!(is_malformed(read_file(&with("salt", salt), PASSWORD)));
    }
    assert!(is_malformed(read_file(
        &with("kdfType", json!(2)),
        PASSWORD
    )));
    assert!(is_malformed(read_file(
        &with("kdfType", json!("0")),
        PASSWORD
    )));
}

#[test]
fn what_the_file_asks_of_the_kdf_is_bounded_before_it_runs() {
    let pbkdf2_cases = [0, 5_000_001, u64::from(u32::MAX) + 2, u64::MAX];
    for iterations in pbkdf2_cases {
        let file = with("kdfIterations", json!(iterations));
        assert!(is_malformed(read_file(&file, PASSWORD)), "{iterations}");
    }
    let argon2_cases = [
        ("kdfIterations", 0),
        ("kdfIterations", 11),
        ("kdfMemory", 0),
        ("kdfMemory", 257),
        ("kdfMemory", u64::MAX),
        ("kdfParallelism", 0),
        ("kdfParallelism", 5),
    ];
    for (member, value) in argon2_cases {
        let mut file = export(PASSWORD, argon2id(), PLAIN);
        file[member] = json!(value);
        assert!(is_malformed(read_file(&file, PASSWORD)), "{member} {value}");
    }
    let mut file = export(PASSWORD, argon2id(), PLAIN);
    file["kdfMemory"] = Value::Null;
    assert!(is_malformed(read_file(&file, PASSWORD)));
}

#[test]
fn the_limits_themselves_are_taken() {
    assert_eq!(count(Some(1), 5, "n").unwrap(), 1);
    assert_eq!(count(Some(5), 5, "n").unwrap(), 5);
    let pbkdf2 = Envelope {
        kdf_type: Some(0),
        iterations: Some(5_000_000),
        ..blank()
    };
    assert!(matches!(
        kdf_of(&pbkdf2),
        Ok(Kdf::Pbkdf2 {
            iterations: 5_000_000
        })
    ));
    let argon2 = Envelope {
        kdf_type: Some(1),
        iterations: Some(10),
        memory: Some(256),
        parallelism: Some(4),
        ..blank()
    };
    assert!(matches!(
        kdf_of(&argon2),
        Ok(Kdf::Argon2id {
            iterations: 10,
            memory_kib: 262_144,
            parallelism: 4
        })
    ));
}

fn blank() -> Envelope {
    Envelope {
        encrypted: true,
        validation: None,
        data: None,
        salt: None,
        kdf_type: None,
        iterations: None,
        memory: None,
        parallelism: None,
    }
}

fn file_with_plain(plain: &[u8]) -> Value {
    let (kdf, members) = pbkdf2();
    let keys = keys_for(PASSWORD, SALT, &kdf);
    let mut file = export(PASSWORD, (kdf, members), PLAIN);
    file["data"] = json!(seal(&keys, [3; 16], plain));
    file
}

#[test]
fn what_opens_but_is_not_an_export_of_bitwarden_is_an_error() {
    for plain in [&b"hello"[..], b"{}", b"[1]", b"\xff\xfe", b"{\"items\":1}"] {
        assert!(
            is_malformed(read_file(&file_with_plain(plain), PASSWORD)),
            "{plain:?}"
        );
    }
    let nested = file_with_plain(br#"{"encrypted":true,"items":[]}"#);
    assert!(is_malformed(read_file(&nested, PASSWORD)));
}

#[test]
fn no_error_says_the_password_or_what_was_decrypted() {
    let files = [
        with("data", json!("2.AA")),
        with("kdfIterations", json!(0)),
        with("salt", json!("")),
        file_with_plain(b"hunter2"),
        export(PASSWORD, pbkdf2(), PLAIN),
    ];
    for file in files {
        let shown = match read_file(&file, "wrong password") {
            Ok(_) => String::new(),
            Err(error) => format!("{error:?} {error}"),
        };
        let shown = shown
            + &read_file(&file, PASSWORD)
                .err()
                .map(|e| format!("{e:?} {e}"))
                .unwrap_or_default();
        assert!(
            !shown.contains(PASSWORD) && !shown.contains("wrong password"),
            "{shown}"
        );
        assert!(!shown.contains("hunter2"), "{shown}");
    }
}
