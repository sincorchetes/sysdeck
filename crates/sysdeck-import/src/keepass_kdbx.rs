//! KDBX 3 and 4, which KeePass, KeePassXC and Passbolt write (`docs/design/keyring.md`, "As
//! built in 8, KeePass"). The file is opened by the `keepass` crate (AES-KDF and Argon2, AES,
//! ChaCha20 and Twofish), after [`header::check`] has bounded what the file asks of the key
//! derivation; what is read out of it goes through the same `build::entries` as every format.

mod header;
pub(crate) mod item;
pub use header::Derivation;
mod memory;

use std::panic::{AssertUnwindSafe, catch_unwind};

use keepass::{
    Database, DatabaseKey,
    db::{DatabaseOpenError, GroupRef},
    error::{CryptographyError, DatabaseKeyError},
};
use sysdeck_vault::{Entry, limits::MAX_ENTRIES};

use crate::{Credentials, Error, LeftOut, MAX_KEY_FILE, build::entries};

/// Deepest nesting of groups that is walked.
const MAX_DEPTH: usize = 64;

/// Whether the bytes begin as a KDBX file does.
pub(crate) fn looks_like(bytes: &[u8]) -> bool {
    bytes.starts_with(&header::MAGIC)
}

pub(crate) fn read(
    bytes: &[u8],
    credentials: &Credentials,
) -> Result<(Vec<Entry>, LeftOut), Error> {
    if !looks_like(bytes) {
        return Err(Error::NotRecognised);
    }
    let derivation = header::check(bytes)?;
    if credentials.is_empty() {
        return Err(Error::NeedsPassword);
    }
    memory::ensure(derivation.memory_kib, memory::available_kib())?;
    let key = key_of(credentials)?;
    let database = catch_unwind(AssertUnwindSafe(|| Database::parse(bytes, key)))
        .map_err(|_| Error::Malformed("the file could not be read".into()))?
        .map_err(open_error)?;
    if database.num_entries() > MAX_ENTRIES {
        return Err(Error::TooMany(database.num_entries()));
    }
    let mut walk = Walk {
        recycle_bin: database.recycle_bin().map(|group| group.id()),
        out: Vec::new(),
        left_out: LeftOut::default(),
    };
    walk.group(&database.root(), &mut Vec::new())?;
    Ok((walk.out, walk.left_out))
}

fn key_of(credentials: &Credentials) -> Result<DatabaseKey, Error> {
    let mut key = DatabaseKey::new();
    if let Some(password) = credentials.password.as_ref().filter(|p| !p.is_empty()) {
        key = key.with_password(password);
    }
    if let Some(file) = &credentials.key_file {
        if file.len() > MAX_KEY_FILE {
            return Err(Error::Malformed("the key file is too big".into()));
        }
        key = key
            .with_keyfile(&mut file.as_slice())
            .map_err(|_| Error::Malformed("the key file cannot be read".into()))?;
    }
    Ok(key)
}

/// What the key derivation of a KDBX file takes, read from its header with no password, so the
/// caller can ask before it runs. A file that is not KDBX is `NotRecognised`, one that asks for
/// more than the bounds is `Malformed`.
pub fn derivation(bytes: &[u8]) -> Result<Derivation, Error> {
    if !looks_like(bytes) {
        return Err(Error::NotRecognised);
    }
    header::check(bytes)
}

/// KDBX 4 checks a MAC before it decrypts, so a wrong key is said. KDBX 3 has none: a wrong key
/// decrypts to noise, whose padding is wrong 255 times in 256, before the check of the first
/// bytes. The padding cannot tell a wrong key from a damaged file, so it is its own error and
/// says both.
fn open_error(error: DatabaseOpenError) -> Error {
    match error {
        DatabaseOpenError::Key(DatabaseKeyError::IncorrectKey) => Error::WrongPassword,
        DatabaseOpenError::Cryptography(CryptographyError::InvalidPadding(_)) => {
            Error::DecryptOrPaddingFailure
        }
        other => Error::Malformed(format!("it cannot be opened ({other})")),
    }
}

/// The groups below the root, with the entries found in them.
struct Walk {
    recycle_bin: Option<keepass::db::GroupId>,
    out: Vec<Entry>,
    left_out: LeftOut,
}

impl Walk {
    /// The entries of a group and of the groups in it; the bin of deleted entries is left alone,
    /// and so is the name of the root, which is the name of the file and not a folder.
    fn group(&mut self, group: &GroupRef<'_>, path: &mut Vec<String>) -> Result<(), Error> {
        if path.len() > MAX_DEPTH {
            return Err(Error::Malformed("the groups are nested too deep".into()));
        }
        let folder = path.join("/");
        for entry in group.entries() {
            let item = item::item(folder.clone(), |name| entry.get(name));
            entries(&item, &mut self.out, &mut self.left_out);
        }
        let bin = self.recycle_bin;
        for child in group.groups().filter(|g| Some(g.id()) != bin) {
            path.push(child.name.clone());
            let result = self.group(&child, path);
            path.pop();
            result?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
