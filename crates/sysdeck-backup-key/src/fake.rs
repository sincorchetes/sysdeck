//! The fakes of the tests of the programs that use this crate: random bytes that a test chooses, and
//! a sealer that keeps what it was given in a file it can read back, sealing nothing.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::{
    error::{KeyError, SealError},
    mode::{CredName, Sealing},
    random::RandomSource,
    sealer::Sealer,
    secret::Secret,
};

/// Bytes from a list, over and over.
pub struct FakeRandom {
    bytes: Vec<u8>,
    at: usize,
    /// How many bytes it has given.
    pub given: usize,
}

impl FakeRandom {
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: bytes.to_vec(),
            at: 0,
            given: 0,
        }
    }
}

impl RandomSource for FakeRandom {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), KeyError> {
        if self.bytes.is_empty() {
            return Err(KeyError::Random);
        }
        for slot in out {
            *slot = self.bytes[self.at % self.bytes.len()];
            self.at += 1;
            self.given += 1;
        }
        Ok(())
    }
}

/// A sealer that writes `FAKE <name> <how> <hex>` and reads it back.
pub struct FakeSealer {
    pub tpm2: bool,
    /// What every call answers with, if set.
    pub fail: Option<SealError>,
    /// What it was asked to seal with, in order.
    pub sealed_with: Vec<Sealing>,
}

impl FakeSealer {
    pub fn new(tpm2: bool) -> Self {
        Self {
            tpm2,
            fail: None,
            sealed_with: Vec::new(),
        }
    }
}

impl Sealer for FakeSealer {
    fn tpm2_available(&mut self) -> bool {
        self.tpm2
    }

    fn seal(
        &mut self,
        name: &CredName,
        secret: &Secret,
        how: &Sealing,
        to: &Path,
    ) -> Result<(), SealError> {
        if let Some(why) = self.fail {
            return Err(why);
        }
        let hex: String = secret.expose().iter().map(|b| format!("{b:02x}")).collect();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(to)
            .map_err(|_| SealError::Exists)?;
        let line = format!("FAKE {} {}\n", name.as_str(), hex);
        file.write_all(line.as_bytes())
            .map_err(|_| SealError::Failed)?;
        self.sealed_with.push(how.clone());
        Ok(())
    }

    fn unseal(&mut self, name: &CredName, from: &Path) -> Result<Secret, SealError> {
        if let Some(why) = self.fail {
            return Err(why);
        }
        let text = fs::read_to_string(from).map_err(|_| SealError::Failed)?;
        let mut words = text.trim_end().split(' ');
        let found = (words.next(), words.next(), words.next());
        let (Some("FAKE"), Some(have), Some(hex)) = found else {
            return Err(SealError::Failed);
        };
        if have != name.as_str() || hex.len() % 2 != 0 {
            return Err(SealError::Failed);
        }
        let bytes: Option<Vec<u8>> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
            .collect();
        Secret::new(bytes.ok_or(SealError::Failed)?).map_err(|_| SealError::Failed)
    }
}
