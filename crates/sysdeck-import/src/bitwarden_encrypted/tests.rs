//! The encrypt side lives here, so that the files read are made by the same rules that read them.

use cbc::cipher::BlockEncryptMut;
use serde_json::{Value, json};

use super::*;
use crate::{Format, read_with};

pub(super) const PASSWORD: &str = "correct horse";
pub(super) const SALT: &str = "c2FsdHNhbHRzYWx0c2FsdA==";
pub(super) const PLAIN: &str = r#"{"folders":[{"id":"f1","name":"Work"}],"items":[
 {"type":1,"name":"Mail","folderId":"f1","login":{"username":"ann","password":"hunter2",
  "uris":[{"uri":"https://mail.test"}]}},{"type":3,"name":"Card"}]}"#;

pub(super) fn keys_for(password: &str, salt: &str, kdf: &Kdf) -> Keys {
    stretch(&master_key(password.as_bytes(), salt.as_bytes(), kdf).unwrap()).unwrap()
}

/// `2.<iv>|<ciphertext>|<mac>` of `plain`, with the pieces encoded as the clients do.
pub(super) fn seal(keys: &Keys, iv: [u8; 16], plain: &[u8]) -> String {
    let mut buffer = plain.to_vec();
    buffer.resize(plain.len() + 16, 0);
    let ciphertext = cbc::Encryptor::<Aes256>::new_from_slices(keys.encrypt.as_ref(), &iv)
        .unwrap()
        .encrypt_padded_mut::<Pkcs7>(&mut buffer, plain.len())
        .unwrap()
        .to_vec();
    let mut mac = Hmac::<Sha256>::new_from_slice(keys.authenticate.as_ref()).unwrap();
    mac.update(&iv);
    mac.update(&ciphertext);
    let mac = mac.finalize().into_bytes();
    format!(
        "2.{}|{}|{}",
        STANDARD.encode(iv),
        STANDARD.encode(ciphertext),
        STANDARD.encode(mac)
    )
}

pub(super) fn pbkdf2() -> (Kdf, Value) {
    let members = json!({"kdfType": 0, "kdfIterations": 1000, "kdfMemory": null,
        "kdfParallelism": null});
    (Kdf::Pbkdf2 { iterations: 1000 }, members)
}

pub(super) fn argon2id() -> (Kdf, Value) {
    let members = json!({"kdfType": 1, "kdfIterations": 2, "kdfMemory": 1, "kdfParallelism": 1});
    let kdf = Kdf::Argon2id {
        iterations: 2,
        memory_kib: 1024,
        parallelism: 1,
    };
    (kdf, members)
}

/// A whole export of `plain`, protected with `password` and the KDF.
pub(super) fn export(password: &str, (kdf, members): (Kdf, Value), plain: &str) -> Value {
    let keys = keys_for(password, SALT, &kdf);
    let mut file = json!({"encrypted": true, "passwordProtected": true, "salt": SALT,
        "encKeyValidation_DO_NOT_EDIT": seal(&keys, [1; 16], b"4f1c0a3e-guid"),
        "data": seal(&keys, [2; 16], plain.as_bytes())});
    file.as_object_mut()
        .unwrap()
        .extend(members.as_object().unwrap().clone());
    file
}

pub(super) fn read_file(file: &Value, password: &str) -> Result<(Vec<Entry>, LeftOut), Error> {
    read(&file.to_string(), &Credentials::with_password(password))
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn an_export_with_pbkdf2_is_read() {
    let (entries, left_out) = read_file(&export(PASSWORD, pbkdf2(), PLAIN), PASSWORD).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "Mail");
    assert_eq!(entries[0].secret.as_str(), "hunter2");
    assert_eq!(entries[0].attributes["folder"], "Work");
    assert_eq!(left_out.other_types, 1);
}

#[test]
fn an_export_with_argon2id_is_read() {
    let (entries, _) = read_file(&export(PASSWORD, argon2id(), PLAIN), PASSWORD).unwrap();
    assert_eq!(entries[0].secret.as_str(), "hunter2");
}

#[test]
fn the_whole_crate_reads_it_by_what_the_file_says() {
    let file = export(PASSWORD, pbkdf2(), PLAIN).to_string();
    assert_eq!(
        crate::detect(file.as_bytes()),
        Some(Format::BitwardenEncryptedJson)
    );
    let imported = read_with(file.as_bytes(), None, &Credentials::with_password(PASSWORD)).unwrap();
    assert_eq!(imported.format, Format::BitwardenEncryptedJson);
    assert_eq!(imported.entries.len(), 1);
    assert_eq!(
        crate::read(file.as_bytes(), None).unwrap_err(),
        Error::NeedsPassword
    );
}

#[test]
fn pbkdf2_is_pbkdf2_hmac_sha256_of_the_password_and_the_salt() {
    let key = |iterations| master_key(b"password", b"salt", &Kdf::Pbkdf2 { iterations });
    assert_eq!(
        key(1).unwrap().as_ref(),
        hex("120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b")
    );
    assert_eq!(
        key(2).unwrap().as_ref(),
        hex("ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43")
    );
}

#[test]
fn argon2id_takes_the_sha256_of_the_salt_as_its_salt() {
    let kdf = Kdf::Argon2id {
        iterations: 2,
        memory_kib: 1024,
        parallelism: 1,
    };
    let made = master_key(b"password", b"salt text", &kdf).unwrap();
    let params = Params::new(1024, 2, 1, Some(32)).unwrap();
    let mut expected = [0_u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(b"password", &Sha256::digest(b"salt text"), &mut expected)
        .unwrap();
    assert_eq!(*made, expected);
}

#[test]
fn the_expansion_is_the_first_block_of_hkdf_expand() {
    let prk: [u8; 32] = hex("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5")
        .try_into()
        .unwrap();
    let info = hex("f0f1f2f3f4f5f6f7f8f9");
    let block = expand(&Zeroizing::new(prk), &info).unwrap();
    assert_eq!(
        block.as_ref(),
        hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf")
    );
}

#[test]
fn the_two_keys_are_made_with_enc_and_mac() {
    let master = Zeroizing::new([7_u8; 32]);
    let keys = stretch(&master).unwrap();
    let hmac = |info: &[u8]| {
        let mut mac = Hmac::<Sha256>::new_from_slice(master.as_ref()).unwrap();
        mac.update(info);
        mac.update(&[1]);
        mac.finalize().into_bytes().to_vec()
    };
    assert_eq!(keys.encrypt.as_ref(), hmac(b"enc"));
    assert_eq!(keys.authenticate.as_ref(), hmac(b"mac"));
}

#[test]
fn what_looks_like_an_encrypted_export_is_told_from_its_beginning() {
    let text = export(PASSWORD, pbkdf2(), PLAIN).to_string();
    assert!(looks_like(&text));
    assert!(looks_like(r#"{"encrypted":true,"salt":"x","data":"2.AAAA"#));
    assert!(looks_like(r#"{ "encrypted" : true, "data" : "2.x"#));
    assert!(!looks_like(r#"{"encrypted":true,"salt":"x"}"#));
    assert!(!looks_like(r#"{"encrypted":false,"data":"2.x"}"#));
    assert!(!looks_like(r#"{"encrypted":true,"data":null}"#));
    assert!(!looks_like(r#"{"encrypted":true,"data" "x"}"#));
    assert!(!looks_like(
        r#"{"folders":[],"items":[{"notes":"{\"encrypted\":true,\"data\":\"x\"}"}]}"#
    ));
    assert!(!looks_like(PLAIN));
}
