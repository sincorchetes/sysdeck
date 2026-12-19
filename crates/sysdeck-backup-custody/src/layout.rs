//! Where the files of the custody are.

use std::path::PathBuf;

use sysdeck_backup_capture::{Owner, Paths};

/// The files that the tool reads and makes. `paths` has the repository, the pin and the record of
/// the recovery key, which are the ones the programs of the repository read too.
#[derive(Debug, Clone)]
pub struct Layout {
    pub paths: Paths,
    /// The credential, sealed: what the units load with `LoadCredentialEncrypted=`.
    pub credential: PathBuf,
    /// One line that says how it was sealed, for whoever asks (the panel will).
    pub sealing: PathBuf,
    /// The user of the repository, to give the repository to it.
    pub owner: Option<Owner>,
    /// Where a key in a plain file may still be, to be moved into custody (`seal`).
    pub legacy_key: PathBuf,
}

/// The name that the credential has inside, and in `LoadCredentialEncrypted=repokey:...`.
pub const CREDENTIAL_NAME: &str = "repokey";
