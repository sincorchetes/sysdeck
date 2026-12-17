//! What the panel knows about the SSH keys of the user.

use sysdeck_strength::Strength;

use crate::kex::Kex;

/// Most keys listed: a person has a handful, and everything read is bounded.
pub const MAX_KEYS: usize = 64;
/// Most entries of the folder looked at.
pub const MAX_ENTRIES: usize = 512;
/// Largest key file read, in bytes. A 16384-bit RSA key is about 12 KiB.
pub const MAX_FILE: u64 = 32 * 1024;
/// Longest name of a key file.
pub const MAX_NAME: usize = 64;
/// Longest comment kept.
pub const MAX_COMMENT: usize = 128;

/// Whether the private half of a key is in the folder, and whether it asks for a passphrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Private {
    /// Only the public key is there.
    Missing,
    Open,
    /// Protected by a passphrase.
    Locked,
}

/// One key of the folder: the public half, and what is known of the private one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The name of its file, without `.pub`.
    pub name: String,
    /// `ed25519`, `rsa-4096`, `ecdsa-p256`...
    pub kind: String,
    /// `SHA256:...`, as `ssh-keygen -l` writes it.
    pub fingerprint: String,
    pub comment: String,
    pub private: Private,
    /// The line of the public key (`ssh-ed25519 AAAA... comment`), for the clipboard.
    pub public_line: String,
}

/// What the panel shows: the keys, and which of them an agent holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub keys: Vec<Key>,
    /// The fingerprints the agent of the session holds; `None` when there is no agent.
    pub agent: Option<Vec<String>>,
    /// The folder the keys are in, as the user wrote it (`~/.ssh`).
    pub folder: String,
    /// What the OpenSSH of the machine does about a quantum computer.
    pub kex: Kex,
}

/// How strong a key is, by its type and its size, which is all the public half says:
/// **weak** is what is not to be made or used any more (DSA, RSA under 2048 bits), **moderate**
/// what is still safe today but not the one to choose (RSA of 2048 bits, ECDSA P-256), and
/// **strong** the rest (Ed25519, RSA of 3072 or more, ECDSA P-384 and P-521, the keys of a
/// security key). `None` for a type that is not known. None of them is post-quantum: OpenSSH has
/// no key of signatures that is, and the key exchange is what protects a recorded session.
pub fn strength(kind: &str) -> Option<Strength> {
    // The names `ssh-key` gives to what it has no word of its own for.
    match kind {
        "ssh-dss" => return Some(Strength::Weak),
        sk if sk.starts_with("sk-") => return Some(Strength::Strong),
        _ => {}
    }
    let (family, size) = kind.split_once('-').unwrap_or((kind, ""));
    match family {
        "ed25519" => Some(Strength::Strong),
        "rsa" => size.parse::<u32>().ok().map(|bits| match bits {
            ..2048 => Strength::Weak,
            2048..3072 => Strength::Moderate,
            _ => Strength::Strong,
        }),
        "ecdsa" => match size {
            "p256" => Some(Strength::Moderate),
            "p384" | "p521" => Some(Strength::Strong),
            _ => None,
        },
        _ => None,
    }
}

impl Snapshot {
    pub fn in_agent(&self, key: &Key) -> bool {
        self.agent
            .as_ref()
            .is_some_and(|held| held.contains(&key.fingerprint))
    }
}

/// Text from a file or a key, safe to draw: no control characters, bounded.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(most)
        .collect()
}

#[cfg(test)]
mod tests;
