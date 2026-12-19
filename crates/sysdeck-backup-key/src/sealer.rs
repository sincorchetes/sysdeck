//! What seals a key and opens it again.

use std::path::Path;

use crate::{
    error::SealError,
    mode::{CredName, Sealing},
    secret::Secret,
};

pub trait Sealer {
    /// Whether the machine has a TPM2 that sealing can use.
    fn tpm2_available(&mut self) -> bool;

    /// Seals `secret` under `name` into the file `to`, which must not be there: nothing is
    /// overwritten, and a file that is made is `0600`.
    fn seal(
        &mut self,
        name: &CredName,
        secret: &Secret,
        how: &Sealing,
        to: &Path,
    ) -> Result<(), SealError>;

    /// The secret that was sealed into `from` under `name`.
    fn unseal(&mut self, name: &CredName, from: &Path) -> Result<Secret, SealError>;
}
