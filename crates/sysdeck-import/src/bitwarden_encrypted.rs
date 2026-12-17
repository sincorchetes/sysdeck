//! The JSON that Bitwarden protects with a password ("Account/Vault export, password protected").
//!
//! The file is `{"encrypted": true, "salt", "kdfType", "kdfIterations", "kdfMemory",
//! "kdfParallelism", "encKeyValidation_DO_NOT_EDIT", "data"}`. The master key is made from the
//! password and the salt (PBKDF2-SHA256, or Argon2id with the SHA-256 of the salt as its salt, as
//! the clients of Bitwarden do), stretched with HKDF-Expand-SHA256 into a key to encrypt and a key
//! to authenticate, and the two strings are `2.<iv>|<ciphertext>|<mac>` (AES-256-CBC, with the
//! HMAC-SHA256 of the iv and the ciphertext checked before anything is decrypted). The plaintext
//! of `data` is the export that is not protected, read by [`crate::bitwarden`].
//!
//! What the file asks of the KDF is bounded before it runs, and nothing here prints the password.

use aes::Aes256;
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{Engine, engine::general_purpose::STANDARD};
use cbc::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sysdeck_vault::Entry;
use zeroize::Zeroizing;

use crate::{Credentials, Error, LeftOut, bitwarden};

const MAX_PBKDF2_ITERATIONS: u64 = 5_000_000;
const MAX_ARGON2_MEMORY_MIB: u64 = 256;
const MAX_ARGON2_ITERATIONS: u64 = 10;
const MAX_ARGON2_PARALLELISM: u64 = 4;
const MAX_SALT: usize = 256;
const KEY_LEN: usize = 32;
const IV_LEN: usize = 16;
const MAC_LEN: usize = 32;

type Key = Zeroizing<[u8; KEY_LEN]>;

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    encrypted: bool,
    #[serde(rename = "encKeyValidation_DO_NOT_EDIT")]
    validation: Option<String>,
    data: Option<String>,
    salt: Option<String>,
    #[serde(rename = "kdfType")]
    kdf_type: Option<u64>,
    #[serde(rename = "kdfIterations")]
    iterations: Option<u64>,
    #[serde(rename = "kdfMemory")]
    memory: Option<u64>,
    #[serde(rename = "kdfParallelism")]
    parallelism: Option<u64>,
}

enum Kdf {
    Pbkdf2 {
        iterations: u32,
    },
    Argon2id {
        iterations: u32,
        memory_kib: u32,
        parallelism: u32,
    },
}

/// A string of type 2: AES-256-CBC with an HMAC-SHA256 of the iv and the ciphertext.
struct EncString {
    iv: [u8; IV_LEN],
    ciphertext: Vec<u8>,
    mac: [u8; MAC_LEN],
}

/// The keys that the master key is stretched into.
struct Keys {
    encrypt: Key,
    authenticate: Key,
}

/// Whether the beginning of a JSON text says it is encrypted and has its data: cheap, and made on
/// text that may be cut anywhere.
pub(crate) fn looks_like(text: &str) -> bool {
    has_member(text, "encrypted", "true") && has_member(text, "data", "\"")
}

/// Whether `"name"` is followed by a colon and then by `value`, blanks apart.
fn has_member(text: &str, name: &str, value: &str) -> bool {
    let key = format!("\"{name}\"");
    text.match_indices(&key).any(|(at, _)| {
        text[at + key.len()..]
            .trim_start()
            .strip_prefix(':')
            .is_some_and(|rest| rest.trim_start().starts_with(value))
    })
}

pub(crate) fn read(text: &str, credentials: &Credentials) -> Result<(Vec<Entry>, LeftOut), Error> {
    let envelope: Envelope = serde_json::from_str(text)
        .map_err(|e| Error::Malformed(format!("line {}, column {}", e.line(), e.column())))?;
    if !envelope.encrypted {
        return Err(Error::NotRecognised);
    }
    let password = credentials
        .password
        .as_ref()
        .filter(|password| !password.is_empty())
        .ok_or(Error::NeedsPassword)?;
    let validation = enc_string(&envelope.validation, "encKeyValidation_DO_NOT_EDIT")?;
    let data = enc_string(&envelope.data, "data")?;
    let salt = required(&envelope.salt, "salt")?;
    if salt.is_empty() || salt.len() > MAX_SALT {
        return Err(malformed("salt"));
    }
    let kdf = kdf_of(&envelope)?;
    let keys = stretch(&master_key(password.as_bytes(), salt.as_bytes(), &kdf)?)?;
    validation.open(&keys).ok_or(Error::WrongPassword)?;
    let plain = data
        .open(&keys)
        .ok_or_else(|| Error::Malformed("data is not authentic".to_owned()))?;
    let plain = std::str::from_utf8(&plain)
        .map_err(|e| Error::Malformed(format!("data is not text (byte {})", e.valid_up_to())))?;
    bitwarden::read(plain).map_err(|error| match error {
        Error::Encrypted => malformed("data is itself encrypted"),
        other => other,
    })
}

fn malformed(what: &str) -> Error {
    Error::Malformed(format!("{what} is not what Bitwarden writes"))
}

fn required<'a>(value: &'a Option<String>, name: &str) -> Result<&'a str, Error> {
    value.as_deref().ok_or_else(|| malformed(name))
}

fn enc_string(value: &Option<String>, name: &str) -> Result<EncString, Error> {
    EncString::parse(required(value, name)?).ok_or_else(|| malformed(name))
}

/// A number the file gives, as a count that is at most `most`.
fn count(value: Option<u64>, most: u64, name: &str) -> Result<u32, Error> {
    value
        .filter(|n| (1..=most).contains(n))
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| malformed(name))
}

fn kdf_of(envelope: &Envelope) -> Result<Kdf, Error> {
    match envelope.kdf_type {
        Some(0) => Ok(Kdf::Pbkdf2 {
            iterations: count(envelope.iterations, MAX_PBKDF2_ITERATIONS, "kdfIterations")?,
        }),
        Some(1) => Ok(Kdf::Argon2id {
            iterations: count(envelope.iterations, MAX_ARGON2_ITERATIONS, "kdfIterations")?,
            memory_kib: count(envelope.memory, MAX_ARGON2_MEMORY_MIB, "kdfMemory")? * 1024,
            parallelism: count(
                envelope.parallelism,
                MAX_ARGON2_PARALLELISM,
                "kdfParallelism",
            )?,
        }),
        _ => Err(malformed("kdfType")),
    }
}

fn master_key(password: &[u8], salt: &[u8], kdf: &Kdf) -> Result<Key, Error> {
    let mut key = Zeroizing::new([0_u8; KEY_LEN]);
    match *kdf {
        Kdf::Pbkdf2 { iterations } => {
            pbkdf2::pbkdf2_hmac::<Sha256>(password, salt, iterations, key.as_mut());
        }
        Kdf::Argon2id {
            iterations,
            memory_kib,
            parallelism,
        } => {
            let params = Params::new(memory_kib, iterations, parallelism, Some(KEY_LEN))
                .map_err(|_| malformed("the parameters of Argon2id"))?;
            Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
                .hash_password_into(password, &Sha256::digest(salt), key.as_mut())
                .map_err(|_| malformed("the parameters of Argon2id"))?;
        }
    }
    Ok(key)
}

/// HKDF-Expand-SHA256 of the master key, for `info`: one block, which is all 32 bytes need.
fn expand(master: &Key, info: &[u8]) -> Result<Key, Error> {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(master.as_ref()).map_err(|_| malformed("the master key"))?;
    mac.update(info);
    mac.update(&[1]);
    Ok(Zeroizing::new(mac.finalize().into_bytes().into()))
}

fn stretch(master: &Key) -> Result<Keys, Error> {
    Ok(Keys {
        encrypt: expand(master, b"enc")?,
        authenticate: expand(master, b"mac")?,
    })
}

impl EncString {
    /// The parts of `2.<iv>|<ciphertext>|<mac>`, with the length of each one checked.
    fn parse(text: &str) -> Option<Self> {
        let rest = text.strip_prefix("2.")?;
        let mut parts = rest.split('|').map(|part| STANDARD.decode(part).ok());
        let (iv, ciphertext, mac) = (parts.next()??, parts.next()??, parts.next()??);
        if parts.next().is_some() || ciphertext.is_empty() || ciphertext.len() % 16 != 0 {
            return None;
        }
        Some(Self {
            iv: iv.try_into().ok()?,
            ciphertext,
            mac: mac.try_into().ok()?,
        })
    }

    /// The plaintext, or `None` if the mac is not the one of the keys (nothing is decrypted
    /// then) or the padding is not right.
    fn open(&self, keys: &Keys) -> Option<Zeroizing<Vec<u8>>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(keys.authenticate.as_ref()).ok()?;
        mac.update(&self.iv);
        mac.update(&self.ciphertext);
        mac.verify_slice(&self.mac).ok()?;
        let mut plain = Zeroizing::new(self.ciphertext.clone());
        let decryptor =
            cbc::Decryptor::<Aes256>::new_from_slices(keys.encrypt.as_ref(), &self.iv).ok()?;
        let length = decryptor
            .decrypt_padded_mut::<Pkcs7>(&mut plain)
            .ok()?
            .len();
        plain.truncate(length);
        Some(plain)
    }
}

#[cfg(test)]
mod hostile_tests;
#[cfg(test)]
mod tests;
