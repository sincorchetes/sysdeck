//! Making, changing and deleting keys.

use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use ssh_key::{
    Algorithm, EcdsaCurve, LineEnding, PrivateKey, PublicKey,
    private::{KeypairData, RsaKeypair},
    rand_core::{OsRng, RngCore},
};

use super::{Error, is_name, path_of, read};
use crate::{
    model::{Key, MAX_COMMENT, clean},
    secret::Passphrase,
};

/// What kind of key to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ed25519,
    Rsa3072,
    Rsa4096,
    EcdsaP256,
}

/// What the user asked to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub name: String,
    pub kind: Kind,
    pub comment: String,
    /// Empty for a key with no passphrase.
    pub passphrase: Passphrase,
}

fn random_key(kind: Kind) -> Result<PrivateKey, Error> {
    let mut rng = OsRng;
    Ok(match kind {
        Kind::Ed25519 => PrivateKey::random(&mut rng, Algorithm::Ed25519)?,
        Kind::EcdsaP256 => PrivateKey::random(
            &mut rng,
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP256,
            },
        )?,
        Kind::Rsa3072 | Kind::Rsa4096 => {
            let bits = if kind == Kind::Rsa3072 { 3072 } else { 4096 };
            let pair = RsaKeypair::random(&mut rng, bits)?;
            PrivateKey::new(KeypairData::from(pair), "")?
        }
    })
}

/// Writes a file that is not there yet, with these rights from the first byte.
fn create_new(path: &Path, mode: u32, bytes: &[u8]) -> Result<(), Error> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Where the bytes of a replacement are written first: beside the file, under a name nobody can
/// guess and no two programs share. It is made with `O_EXCL`, so nothing planted under it is
/// followed or taken over.
pub(super) fn temporary_for(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let mut random = [0u8; 8];
    OsRng.fill_bytes(&mut random);
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    path.with_file_name(format!(".{name}.{suffix}.sysdeck-tmp"))
}

/// Replaces a file with these bytes, all or nothing: they are written beside it and moved over.
fn replace(path: &Path, mode: u32, bytes: &[u8]) -> Result<(), Error> {
    let temporary = temporary_for(path);
    let done = create_new(&temporary, mode, bytes).and_then(|()| Ok(fs::rename(&temporary, path)?));
    if done.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    done
}

fn ensure_folder(folder: &Path) -> Result<(), Error> {
    if folder.is_dir() {
        return Ok(());
    }
    Ok(fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?)
}

pub(super) fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Makes a key: the private file with rights `0600` and the public one with `0644`. Nothing
/// that is there is replaced.
pub fn generate(folder: &Path, spec: &Spec) -> Result<Key, Error> {
    if !is_name(&spec.name) {
        return Err(Error::BadName);
    }
    ensure_folder(folder)?;
    let (private_path, public_path) = (
        path_of(folder, &spec.name, false),
        path_of(folder, &spec.name, true),
    );
    if is_there(&private_path) || is_there(&public_path) {
        return Err(Error::Exists);
    }
    let mut key = random_key(spec.kind)?;
    key.set_comment(clean(&spec.comment, MAX_COMMENT).trim());
    let public = key.public_key().to_openssh()?;
    let stored = if spec.passphrase.is_empty() {
        key
    } else {
        key.encrypt(&mut OsRng, spec.passphrase.as_str())?
    };
    let text = stored.to_openssh(LineEnding::LF)?;
    create_new(&private_path, 0o600, text.as_bytes())?;
    if let Err(error) = create_new(&public_path, 0o644, format!("{public}\n").as_bytes()) {
        let _ = fs::remove_file(&private_path);
        return Err(error);
    }
    read::one(folder, &spec.name).ok_or(Error::Missing)
}

/// The key `name`, if it is still the one with this fingerprint.
fn pinned(folder: &Path, name: &str, fingerprint: &str) -> Result<Key, Error> {
    if !is_name(name) {
        return Err(Error::BadName);
    }
    let key = read::one(folder, name).ok_or(Error::Missing)?;
    if key.fingerprint == fingerprint {
        Ok(key)
    } else {
        Err(Error::Changed)
    }
}

/// Deletes both files of a key, if it is still the one the user saw.
pub fn delete(folder: &Path, name: &str, fingerprint: &str) -> Result<(), Error> {
    pinned(folder, name, fingerprint)?;
    for public in [false, true] {
        let path = path_of(folder, name, public);
        if fs::symlink_metadata(&path).is_ok_and(|info| info.is_file()) {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Changes the comment of the public key (the line of `name.pub`), which is the one that is
/// shown and copied. The private file is not touched: its comment is inside, and locked.
pub fn set_comment(
    folder: &Path,
    name: &str,
    fingerprint: &str,
    comment: &str,
) -> Result<(), Error> {
    let key = pinned(folder, name, fingerprint)?;
    let mut public = PublicKey::from_openssh(&key.public_line)?;
    public.set_comment(clean(comment, MAX_COMMENT).trim());
    let line = format!("{}\n", public.to_openssh()?);
    replace(&path_of(folder, name, true), 0o644, line.as_bytes())
}

/// Locks, unlocks or changes the passphrase of the private key. `old` is only needed when
/// it is locked; an empty `new` leaves it with no passphrase.
pub fn change_passphrase(
    folder: &Path,
    name: &str,
    fingerprint: &str,
    old: &Passphrase,
    new: &Passphrase,
) -> Result<(), Error> {
    pinned(folder, name, fingerprint)?;
    let path = path_of(folder, name, false);
    let text = fs::read_to_string(&path).map_err(|_| Error::NoPrivate)?;
    let mut key = PrivateKey::from_openssh(&text)?;
    if key.is_encrypted() {
        key = key.decrypt(old.as_str()).map_err(|_| Error::Passphrase)?;
    }
    if !new.is_empty() {
        key = key.encrypt(&mut OsRng, new.as_str())?;
    }
    let text = key.to_openssh(LineEnding::LF)?;
    replace(&path, 0o600, text.as_bytes())
}

/// The public key of `name`, if it is still the one with this fingerprint.
pub fn public_key(folder: &Path, name: &str, fingerprint: &str) -> Result<PublicKey, Error> {
    let key = pinned(folder, name, fingerprint)?;
    Ok(PublicKey::from_openssh(&key.public_line)?)
}

/// The private key of `name`, opened with the passphrase if it has one, if it is still the
/// one with this fingerprint.
pub fn private_key(
    folder: &Path,
    name: &str,
    fingerprint: &str,
    passphrase: &Passphrase,
) -> Result<PrivateKey, Error> {
    pinned(folder, name, fingerprint)?;
    let text = fs::read_to_string(path_of(folder, name, false)).map_err(|_| Error::NoPrivate)?;
    let key = PrivateKey::from_openssh(&text)?;
    if key.is_encrypted() {
        key.decrypt(passphrase.as_str())
            .map_err(|_| Error::Passphrase)
    } else {
        Ok(key)
    }
}
