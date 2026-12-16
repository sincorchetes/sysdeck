//! Listing the keys of a folder.

use std::{collections::BTreeMap, fs, io::Read, path::Path};

use ssh_key::{Algorithm, EcdsaCurve, HashAlg, PrivateKey, PublicKey};

use super::{Error, is_name, path_of};
use crate::model::{Key, MAX_COMMENT, MAX_ENTRIES, MAX_FILE, MAX_KEYS, Private, clean};

const PRIVATE_HEADER: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";

/// The text of a regular file (not a link, not a folder) of at most `MAX_FILE` bytes, or
/// `None` for anything else, a file that cannot be read included.
fn small_text(path: &Path) -> Option<String> {
    let info = fs::symlink_metadata(path).ok()?;
    if !info.is_file() || info.len() > MAX_FILE {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// What kind of key it is, in the words `ssh-keygen -l` uses for the size.
pub(super) fn kind_of(key: &PublicKey) -> String {
    match key.algorithm() {
        Algorithm::Ed25519 => "ed25519".to_owned(),
        Algorithm::Rsa { .. } => {
            let bits = key
                .key_data()
                .rsa()
                .and_then(|rsa| rsa.n.as_positive_bytes())
                .map_or(0, |bytes| bytes.len() * 8);
            format!("rsa-{bits}")
        }
        Algorithm::Ecdsa { curve } => match curve {
            EcdsaCurve::NistP256 => "ecdsa-p256".to_owned(),
            EcdsaCurve::NistP384 => "ecdsa-p384".to_owned(),
            EcdsaCurve::NistP521 => "ecdsa-p521".to_owned(),
        },
        other => clean(other.as_str(), 24),
    }
}

fn describe(name: &str, public: &PublicKey, private: Private) -> Option<Key> {
    Some(Key {
        name: name.to_owned(),
        kind: kind_of(public),
        fingerprint: public.fingerprint(HashAlg::Sha256).to_string(),
        comment: clean(public.comment(), MAX_COMMENT),
        private,
        public_line: public.to_openssh().ok()?,
    })
}

/// The private half of the key `name`: whether it is there and whether it is locked, and
/// the public key it holds (so a private key without a `.pub` is still listed).
fn private_half(folder: &Path, name: &str) -> (Private, Option<PublicKey>) {
    let Some(text) = small_text(&path_of(folder, name, false)) else {
        return (Private::Missing, None);
    };
    if !text.starts_with(PRIVATE_HEADER) {
        return (Private::Missing, None);
    }
    match PrivateKey::from_openssh(&text) {
        Ok(key) => {
            let state = if key.is_encrypted() {
                Private::Locked
            } else {
                Private::Open
            };
            (state, Some(key.public_key().clone()))
        }
        Err(_) => (Private::Missing, None),
    }
}

/// The keys in `folder`, by name. A folder that is not there has none. Files that are not
/// keys (`config`, `known_hosts`, `authorized_keys`...) are not listed.
pub fn list(folder: &Path) -> Result<Vec<Key>, Error> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(error.into()),
    };
    let mut names = BTreeMap::new();
    for entry in entries.take(MAX_ENTRIES).flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let stem = file.strip_suffix(".pub").unwrap_or(&file);
        if is_name(stem) {
            names.insert(stem.to_owned(), ());
        }
    }
    let keys = names
        .keys()
        .filter_map(|name| one(folder, name))
        .take(MAX_KEYS)
        .collect();
    Ok(keys)
}

/// The key called `name`, read from the files of its pair, if there is one.
pub(super) fn one(folder: &Path, name: &str) -> Option<Key> {
    if !is_name(name) {
        return None;
    }
    let (private, from_private) = private_half(folder, name);
    let from_public = small_text(&path_of(folder, name, true))
        .and_then(|text| PublicKey::from_openssh(text.lines().next()?).ok());
    let public = from_public.or(from_private)?;
    describe(name, &public, private)
}
