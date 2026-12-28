//! How a key is sealed, and the name it is given.

use crate::error::KeyError;

/// What the key is sealed to, best first. A bare file with the key in the clear is not a mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The TPM2 of this machine alone.
    Tpm2,
    /// The TPM2 and the key of the host.
    Tpm2AndHost,
    /// The key of the host (`/var/lib/systemd/credential.secret`): for a machine with no TPM2.
    /// It keeps a copied credential file closed, not a copied disk.
    Host,
}

impl Mode {
    pub fn flag(self) -> &'static str {
        match self {
            Self::Tpm2 => "tpm2",
            Self::Tpm2AndHost => "host+tpm2",
            Self::Host => "host",
        }
    }

    pub fn uses_tpm(self) -> bool {
        self != Self::Host
    }
}

/// The registers of the TPM2 that the sealing is tied to: the state of the firmware that a change
/// of would leave the key unreadable, and why the recovery key is not optional.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pcrs(Vec<u8>);

impl Pcrs {
    /// Register 7 only: the state of Secure Boot. It survives the update of a kernel.
    pub fn secure_boot() -> Self {
        Self(vec![7])
    }

    /// Up to 24 registers, 0 to 23, each once; at least one.
    pub fn new(mut list: Vec<u8>) -> Result<Self, KeyError> {
        list.sort_unstable();
        let unique = list.iter().zip(list.iter().skip(1)).all(|(a, b)| a != b);
        if list.is_empty() || list.len() > 24 || list.iter().any(|n| *n > 23) || !unique {
            return Err(KeyError::Invalid(
                "the registers are 0 to 23, each once, at least one",
            ));
        }
        Ok(Self(list))
    }

    fn argument(&self) -> String {
        let list: Vec<String> = self.0.iter().map(u8::to_string).collect();
        list.join("+")
    }

    pub fn list(&self) -> &[u8] {
        &self.0
    }
}

/// What `systemd-creds encrypt` is told about the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealing {
    mode: Mode,
    pcrs: Pcrs,
}

impl Sealing {
    pub fn new(mode: Mode, pcrs: Pcrs) -> Self {
        Self { mode, pcrs }
    }

    /// The best that the machine can do: the TPM2 if it has one, and the key of the host if not.
    pub fn best(tpm2_available: bool, pcrs: Pcrs) -> Self {
        let mode = if tpm2_available {
            Mode::Tpm2
        } else {
            Mode::Host
        };
        Self { mode, pcrs }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn pcrs(&self) -> &Pcrs {
        &self.pcrs
    }

    /// The options of `systemd-creds encrypt`, one argument each.
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = vec![format!("--with-key={}", self.mode.flag())];
        if self.mode.uses_tpm() {
            arguments.push(format!("--tpm2-pcrs={}", self.pcrs.argument()));
        }
        arguments
    }

    /// What is written down about it, for the panel and the record: the mode and the registers.
    pub fn describe(&self) -> String {
        if self.mode.uses_tpm() {
            format!("{} pcrs={}", self.mode.flag(), self.pcrs.argument())
        } else {
            self.mode.flag().to_owned()
        }
    }
}

/// The name that a credential has inside (`LoadCredentialEncrypted=<name>:<file>` must say the
/// same): letters, digits and `_ . -`, 1 to 64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredName(String);

impl CredName {
    pub fn new(text: &str) -> Result<Self, KeyError> {
        let plain = !text.is_empty()
            && text.len() <= 64
            && !text.starts_with('-')
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
        if plain {
            Ok(Self(text.to_owned()))
        } else {
            Err(KeyError::Invalid(
                "a credential name is letters, digits and _ . -, 1 to 64",
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
