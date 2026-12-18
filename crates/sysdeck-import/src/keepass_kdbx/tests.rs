//! The files that KeePassXC 2.8 wrote (`keepassxc-cli`, committed under `tests/fixtures`): KDBX
//! 3.1, AES-KDF, and the three ways of opening them (each takes ten seconds to derive in a build
//! with no optimization, so the cases of a wrong key, a cut file and a changed byte are tried on
//! a file of ours with five rounds, `v3.rs`). The key file is `xc.keyx`.

mod hostile;
mod v3;
mod v4;

use sysdeck_vault::{Entry, Kind};
use zeroize::Zeroizing;

use super::header::MAGIC;
use crate::{Credentials, Error, Format, Imported, detect, read_with};

const PASSWORD_ONLY: &[u8] = include_bytes!("../../tests/fixtures/xc-password.kdbx");
const KEY_FILE_ONLY: &[u8] = include_bytes!("../../tests/fixtures/xc-keyfile.kdbx");
const BOTH: &[u8] = include_bytes!("../../tests/fixtures/xc-both.kdbx");
const KEY_FILE: &[u8] = include_bytes!("../../tests/fixtures/xc.keyx");
const PASSWORD: &str = "correct horse";
const BOTH_PASSWORD: &str = "pw+key";

pub(super) fn with_key_file(password: Option<&str>, key_file: &[u8]) -> Credentials {
    Credentials {
        password: password.map(|p| Zeroizing::new(p.to_owned())),
        key_file: Some(Zeroizing::new(key_file.to_vec())),
    }
}

pub(super) fn open(bytes: &[u8], credentials: &Credentials) -> Result<Imported, Error> {
    read_with(bytes, None, credentials)
}

/// A file with one entry whose key derivation costs nothing, under the key that is given.
fn cheap(password: Option<&str>, key_file: Option<&[u8]>) -> Vec<u8> {
    let body = v3::group("Database", &v3::entry("One", "u", "p", ""));
    v3::file(&body, password, key_file)
}

pub(super) fn get<'a>(imported: &'a Imported, name: &str) -> &'a Entry {
    imported
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name}: {:?}", imported.entries))
}

fn check_keepassxc_entries(imported: &Imported, with_plain: bool) {
    assert_eq!(imported.format, Format::KeePassKdbx);
    let gmail = get(imported, "Gmail");
    assert_eq!(gmail.kind, Kind::Password);
    assert_eq!(gmail.secret.as_str(), "s3cret-gmail");
    assert_eq!(gmail.attributes["user"], "alice");
    assert_eq!(gmail.attributes["url"], "https://mail.example");
    assert_eq!(gmail.attributes["folder"], "Email");
    assert_eq!(gmail.notes.as_str(), "line one");
    assert_eq!(imported.entries.len(), if with_plain { 2 } else { 1 });
    if with_plain {
        let plain = get(imported, "Plain");
        assert_eq!(plain.secret.as_str(), "rootpw");
        assert!(!plain.attributes.contains_key("folder"));
    }
}

#[test]
fn the_magic_is_the_one_of_kdbx_and_a_file_is_found_by_it() {
    assert_eq!(MAGIC, [0x03, 0xD9, 0xA2, 0x9A, 0x67, 0xFB, 0x4B, 0xB5]);
    assert_eq!(detect(PASSWORD_ONLY), Some(Format::KeePassKdbx));
    assert_eq!(detect(&MAGIC), Some(Format::KeePassKdbx));
    assert_eq!(detect(&MAGIC[..7]), None);
    let old_keepass = [0x03, 0xD9, 0xA2, 0x9A, 0x65, 0xFB, 0x4B, 0xB5];
    assert_eq!(detect(&old_keepass), None, "KDB 1 is not read");
}

#[test]
fn a_file_written_by_keepassxc_opens_with_its_password() {
    let imported = open(PASSWORD_ONLY, &Credentials::with_password(PASSWORD)).unwrap();
    check_keepassxc_entries(&imported, true);
    assert_eq!(imported.left_out, crate::LeftOut::default());
}

#[test]
fn a_file_written_by_keepassxc_opens_with_its_key_file_alone() {
    let imported = open(KEY_FILE_ONLY, &with_key_file(None, KEY_FILE)).unwrap();
    check_keepassxc_entries(&imported, false);
}

/// A KDBX 4 file (Argon2d) that `pykeepass` wrote, a program other than the one that reads it.
#[test]
fn a_kdbx_4_file_that_pykeepass_wrote_opens() {
    let bytes = include_bytes!("../../tests/fixtures/pykeepass-v4.kdbx");
    assert_eq!(bytes[8..12], [0, 0, 4, 0], "it is version 4");
    let imported = open(bytes, &Credentials::with_password(PASSWORD)).unwrap();
    check_keepassxc_entries(&imported, true);
    assert_eq!(
        open(bytes, &Credentials::with_password("not it")).unwrap_err(),
        Error::WrongPassword
    );
}

#[test]
fn a_file_with_a_password_and_a_key_file_opens_with_both() {
    let imported = open(BOTH, &with_key_file(Some(BOTH_PASSWORD), KEY_FILE)).unwrap();
    check_keepassxc_entries(&imported, false);
}

#[test]
fn an_empty_password_next_to_a_key_file_is_no_password() {
    let credentials = with_key_file(Some(""), KEY_FILE);
    check_keepassxc_entries(&open(KEY_FILE_ONLY, &credentials).unwrap(), false);
}

#[test]
fn what_does_not_open_the_file_is_a_wrong_password_and_nothing_else() {
    let (key, other_key) = (b"a key file".as_slice(), b"some other key file".as_slice());
    let password_only = cheap(Some("pw"), None);
    let key_only = cheap(None, Some(key));
    let both = cheap(Some("pw"), Some(key));
    let cases: [(&[u8], Credentials); 7] = [
        (&password_only, Credentials::with_password("not it")),
        (&password_only, with_key_file(None, key)),
        (&key_only, with_key_file(None, other_key)),
        (&key_only, Credentials::with_password("pw")),
        (&both, Credentials::with_password("pw")),
        (&both, with_key_file(None, key)),
        (&both, with_key_file(Some("not it"), key)),
    ];
    for (n, (bytes, credentials)) in cases.iter().enumerate() {
        // The files are KDBX 3 (no MAC): the padding of noise is wrong 255 times in 256, and
        // the check of the first bytes says the key is wrong the other time.
        let error = open(bytes, credentials).unwrap_err();
        assert!(
            matches!(error, Error::WrongPassword | Error::DecryptOrPaddingFailure),
            "case {n}: {error:?}"
        );
    }
}

#[test]
fn the_real_file_with_a_wrong_password_does_not_open() {
    let wrong = Credentials::with_password("not it");
    assert_eq!(
        open(PASSWORD_ONLY, &wrong).unwrap_err(),
        Error::DecryptOrPaddingFailure
    );
}

#[test]
fn a_file_with_nothing_to_open_it_asks_for_a_password() {
    for credentials in [Credentials::default(), Credentials::with_password("")] {
        assert_eq!(
            open(PASSWORD_ONLY, &credentials).unwrap_err(),
            Error::NeedsPassword
        );
    }
    let empty_with_nothing = Credentials {
        password: Some(Zeroizing::new(String::new())),
        key_file: None,
    };
    assert_eq!(
        open(BOTH, &empty_with_nothing).unwrap_err(),
        Error::NeedsPassword
    );
}

#[test]
fn a_key_file_that_is_too_big_is_refused_before_it_is_used() {
    let file = cheap(None, Some(&vec![7u8; crate::MAX_KEY_FILE]));
    let big = vec![7u8; crate::MAX_KEY_FILE + 1];
    let error = open(&file, &with_key_file(None, &big)).unwrap_err();
    assert!(matches!(error, Error::Malformed(_)), "{error:?}");
    let biggest = vec![7u8; crate::MAX_KEY_FILE];
    assert_eq!(
        open(&file, &with_key_file(None, &biggest))
            .unwrap()
            .entries
            .len(),
        1
    );
}

/// A KDBX 3 has no MAC: a cut in its encrypted part ends in a bad padding, which is not a wrong
/// password and says so.
#[test]
fn a_bad_padding_of_a_kdbx_3_says_the_password_or_the_file() {
    let whole = cheap(Some("pw"), None);
    let result = open(&whole[..224], &Credentials::with_password("pw"));
    let error = result.unwrap_err();
    assert_eq!(error, Error::DecryptOrPaddingFailure);
    let said = error.to_string();
    assert!(
        said.contains("password") && said.contains("damaged"),
        "{said}"
    );
}

#[test]
fn a_file_cut_anywhere_is_an_error_and_never_a_panic() {
    let whole = cheap(Some("pw"), None);
    let credentials = Credentials::with_password("pw");
    for cut in (0..whole.len())
        .step_by(7)
        .chain([whole.len() - 1, whole.len() - 16])
    {
        let result = open(&whole[..cut], &credentials);
        assert!(
            matches!(
                result,
                Err(Error::NotRecognised
                    | Error::Malformed(_)
                    | Error::WrongPassword
                    | Error::DecryptOrPaddingFailure)
            ),
            "cut at {cut}: {result:?}"
        );
    }
    for cut in [8, 11, 12, 20, 60, 100, 200] {
        let result = open(&PASSWORD_ONLY[..cut], &Credentials::with_password(PASSWORD));
        assert!(
            matches!(result, Err(Error::Malformed(_))),
            "cut at {cut}: {result:?}"
        );
    }
    let too_short = open(&PASSWORD_ONLY[..7], &Credentials::with_password(PASSWORD));
    assert_eq!(too_short.unwrap_err(), Error::NotRecognised);
}

#[test]
fn a_file_with_a_byte_changed_does_not_open() {
    let whole = cheap(Some("pw"), None);
    let credentials = Credentials::with_password("pw");
    let body = whole.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    for position in (body..body + 16).chain([whole.len() - 1]) {
        let mut bytes = whole.clone();
        bytes[position] ^= 0x55;
        assert!(open(&bytes, &credentials).is_err(), "byte {position}");
    }
}

#[test]
fn bytes_that_are_not_kdbx_are_not_recognised_when_the_format_is_forced() {
    let result = read_with(
        b"not a database",
        Some(Format::KeePassKdbx),
        &Credentials::with_password("x"),
    );
    assert_eq!(result.unwrap_err(), Error::NotRecognised);
}
