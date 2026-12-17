//! Building the database in memory and saving it with a key.

use std::collections::HashMap;

use keepass::{
    Database, DatabaseKey,
    config::{CompressionConfig, DatabaseConfig, InnerCipherConfig, KdfConfig, OuterCipherConfig},
    db::{GroupId, fields},
};
use zeroize::Zeroizing;

use crate::{Error, Record};

/// Most entries written: what a vault holds.
const MAX_RECORDS: usize = 4096;

/// What opening the file costs whoever has it and wants to guess the password. The default is
/// what a file that leaves the machine should cost; the tests use a cheap one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// In KiB.
    pub memory_kib: u64,
    pub passes: u64,
    pub lanes: u32,
}

impl Default for Cost {
    /// 128 MiB, 4 passes, 2 lanes: about a second on a laptop, and well within what KeePassXC
    /// opens.
    fn default() -> Self {
        Self {
            memory_kib: 128 * 1024,
            passes: 4,
            lanes: 2,
        }
    }
}

fn config(cost: Cost) -> DatabaseConfig {
    let mut config = DatabaseConfig::default();
    config.outer_cipher_config = OuterCipherConfig::AES256;
    config.inner_cipher_config = InnerCipherConfig::ChaCha20;
    config.compression_config = CompressionConfig::GZip;
    // The default is Argon2d at version 1.3; it is made Argon2id with the cost asked for.
    if let KdfConfig::Argon2 { version, .. } = config.kdf_config {
        config.kdf_config = KdfConfig::Argon2id {
            iterations: cost.passes,
            memory: cost.memory_kib * 1024,
            parallelism: cost.lanes,
            version,
        };
    }
    config
}

fn attribute<'a>(record: &'a Record, name: &str) -> &'a str {
    record.attributes.get(name).map_or("", String::as_str)
}

/// The address of a code as KeePassXC reads it in its `otp` field: the secret as it is if it is
/// an address already, and an address made of it if it is only the secret.
fn otp_of(record: &Record) -> Zeroizing<String> {
    let secret = record.secret.trim();
    if secret.to_ascii_lowercase().starts_with("otpauth:") {
        return Zeroizing::new(secret.to_owned());
    }
    let label: String = record
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_string()
            } else {
                format!("%{:02X}", c as u32 & 0xff)
            }
        })
        .collect();
    let compact: String = secret.chars().filter(|c| !c.is_whitespace()).collect();
    Zeroizing::new(format!("otpauth://totp/{label}?secret={compact}"))
}

/// Writes `records` as a KDBX 4 file protected with `password`.
pub fn kdbx(records: &[Record], password: &str, cost: Cost) -> Result<Zeroizing<Vec<u8>>, Error> {
    if password.is_empty() {
        return Err(Error::NoPassword);
    }
    if records.len() > MAX_RECORDS {
        return Err(Error::TooMany(records.len()));
    }
    let mut database = Database::with_config(config(cost));
    let mut groups: HashMap<String, GroupId> = HashMap::new();
    for record in records.iter().filter(|r| r.kind != "network") {
        let folder = attribute(record, "folder");
        let group = match (folder.is_empty(), groups.get(folder)) {
            (true, _) => None,
            (false, Some(id)) => Some(*id),
            (false, None) => {
                let mut root = database.root_mut();
                let mut group = root.add_group();
                group.name = folder.to_owned();
                let id = group.id();
                groups.insert(folder.to_owned(), id);
                Some(id)
            }
        };
        let mut parent = match group {
            Some(id) => database
                .group_mut(id)
                .ok_or_else(|| Error::Failed("a group was lost".into()))?,
            None => database.root_mut(),
        };
        let mut entry = parent.add_entry();
        entry.set_unprotected(fields::TITLE, record.name.clone());
        entry.set_unprotected(fields::USERNAME, attribute(record, "user"));
        entry.set_unprotected(fields::URL, attribute(record, "url"));
        if !record.notes.is_empty() {
            entry.set_unprotected(fields::NOTES, record.notes.as_str());
        }
        if record.kind == "totp" {
            entry.set_protected(fields::OTP, otp_of(record).as_str());
        } else {
            entry.set_protected(fields::PASSWORD, record.secret.as_str());
        }
    }
    let mut bytes = Zeroizing::new(Vec::new());
    database
        .save(&mut *bytes, DatabaseKey::new().with_password(password))
        .map_err(|e| Error::Failed(e.to_string()))?;
    Ok(bytes)
}
