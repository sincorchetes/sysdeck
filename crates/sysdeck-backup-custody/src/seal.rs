//! Sealing the key, checking the seal, and moving a repository that has its key in a file.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;

use sysdeck_backup_capture::{read_pin, repository_folder, write_pin};
use sysdeck_backup_key::{CredName, Pcrs, RandomSource, Sealer, Sealing, Secret};
use sysdeck_backup_repo::{Password, RepoId, Repository, RusticRepository};

use crate::{
    console::Console,
    error::Error,
    layout::{CREDENTIAL_NAME, Layout},
    recovery,
    setup::Done,
};

/// A key in a plain file is a few dozen bytes.
const MAX_PLAIN: u64 = 4096;

pub(crate) fn credential_name() -> Result<CredName, Error> {
    Ok(CredName::new(CREDENTIAL_NAME)?)
}

pub(crate) fn exists(path: &std::path::Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The key as the library takes it: text. It is checked where it is, so that the one copy made
/// is the one that the password holds and wipes; a key that is not text leaves no copy behind
/// either (finding A-30 of the audit of 2026-12-29).
pub(crate) fn password(key: &Secret) -> Result<Password, Error> {
    let text = std::str::from_utf8(key.expose()).map_err(|_| Error::Mismatch)?;
    Ok(Password::new(text.to_owned())?)
}

/// Seals `key` into the credential file, writes down how, opens it again and compares. A seal
/// that does not give the key back is removed, and the error says so. If the credential is there
/// already it is **not** touched: it is opened and must be this key.
pub(crate) fn seal_and_check(
    layout: &Layout,
    sealer: &mut impl Sealer,
    key: &Secret,
) -> Result<String, Error> {
    let name = credential_name()?;
    if exists(&layout.credential) {
        let back = sealer.unseal(&name, &layout.credential)?;
        return if back.expose() == key.expose() {
            Ok(fs::read_to_string(&layout.sealing)
                .unwrap_or_default()
                .trim()
                .to_owned())
        } else {
            Err(Error::Exists("a sealed credential of another key"))
        };
    }
    let how = Sealing::best(sealer.tpm2_available(), Pcrs::secure_boot());
    sealer.seal(&name, key, &how, &layout.credential)?;
    let described = how.describe();
    let mut record = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&layout.sealing)
        .map_err(|_| Error::Exists("the record of how the key was sealed"))?;
    record
        .write_all(format!("{described}\n").as_bytes())
        .map_err(|_| Error::Io("the record of how the key was sealed"))?;
    let back = sealer.unseal(&name, &layout.credential);
    if !matches!(&back, Ok(back) if back.expose() == key.expose()) {
        let _ = fs::remove_file(&layout.credential);
        let _ = fs::remove_file(&layout.sealing);
        return Err(back.err().map_or(Error::Mismatch, Error::Seal));
    }
    Ok(described)
}

fn read_plain(layout: &Layout) -> Result<Secret, Error> {
    let mut bytes = Vec::new();
    fs::File::open(&layout.legacy_key)
        .and_then(|file| file.take(MAX_PLAIN + 1).read_to_end(&mut bytes))
        .map_err(|_| Error::Unready(sysdeck_backup_capture::Unready::Key))?;
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    if bytes.len() as u64 > MAX_PLAIN {
        return Err(Error::Unready(sysdeck_backup_capture::Unready::Key));
    }
    Ok(Secret::new(bytes)?)
}

/// Moves a repository that has its key in a plain file into custody. **The plain file is the last
/// thing that goes**: after the sealed key has given the key back, has opened the repository, and the
/// recovery key has been confirmed. If any of that fails the file is still there and the repository
/// is as it was (the pin and the marker, if they were missing, are the only things written).
pub fn migrate(
    layout: &Layout,
    sealer: &mut impl Sealer,
    random: &mut impl RandomSource,
    console: &mut impl Console,
    now: u64,
) -> Result<Done, Error> {
    let paths = &layout.paths;
    if exists(&paths.recovery) {
        return Err(Error::Exists("the record of the recovery key"));
    }
    let folder = repository_folder(paths)
        .ok_or(Error::Unready(sysdeck_backup_capture::Unready::Repository))?;
    let plain = read_plain(layout)?;
    let found = RusticRepository::open(&folder, &password(&plain)?)?;
    let id = pinned(layout, &found)?;
    let sealing = seal_and_check(layout, sealer, &plain)?;
    let mut repo = RusticRepository::open(&folder, &password(&plain)?)?;
    recovery::confirm(layout, &mut repo, &folder, &id, random, console, now)?;
    recovery::hand_over(layout, &folder)?;
    fs::remove_file(&layout.legacy_key).map_err(|_| Error::Io("the removal of the plain key"))?;
    Ok(Done {
        sealing,
        repository: id,
    })
}

/// The pin: written if there is none (and the marker with it), and the same one if there is.
pub(crate) fn pinned(layout: &Layout, repo: &RusticRepository) -> Result<RepoId, Error> {
    let id = repo.pin().id;
    match read_pin(&layout.paths) {
        Ok(pinned) if pinned == id => Ok(id),
        Ok(_) => Err(Error::Exists("a pin of another repository")),
        Err(_) if !exists(&layout.paths.pin) => {
            let _ = repo.adopt();
            write_pin(&layout.paths, &id)?;
            Ok(id)
        }
        Err(why) => Err(Error::Unready(why)),
    }
}
