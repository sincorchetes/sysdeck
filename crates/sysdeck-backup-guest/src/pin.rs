//! What a machine is pinned by: the list of its disks, not its whole XML. A memory or a network card
//! edited changes the XML and nothing that a freeze depends on; a disk added, moved or made writable
//! changes this.

use std::fmt;

use sha2::{Digest, Sha256};
use sysdeck_machine_xml::{GuestDisk, GuestDiskSource};

/// Said in the hash, so that a later way of writing the list cannot give the same pin by chance.
const VERSION: &str = "sysdeck-guest-disks-1";

/// The SHA-256 of the canonical list of disks of a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiskPin([u8; 32]);

impl DiskPin {
    /// Of the disks that `guest_disks` read. Each disk is a line (what it is, where, whether it is
    /// writable; each text with its length, so that no name can pass for two), and the lines are
    /// **sorted**: the order of the disks in the document does not matter, and two equal disks do.
    pub fn of(disks: &[GuestDisk]) -> Self {
        let mut lines: Vec<String> = disks.iter().map(line).collect();
        lines.sort();
        let mut hash = Sha256::new();
        hash.update(VERSION.as_bytes());
        for line in lines {
            hash.update(b"\n");
            hash.update(line.as_bytes());
        }
        Self(hash.finalize().into())
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// 64 digits in lower case, nothing else.
    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != 64 {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let [high, low] = <[u8; 2]>::try_from(pair).ok()?;
            *byte = digit(high)?.checked_mul(16)?.checked_add(digit(low)?)?;
        }
        Some(Self(bytes))
    }
}

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' | b'a'..=b'f' => u8::try_from(char::from(byte).to_digit(16)?).ok(),
        _ => None,
    }
}

impl fmt::Display for DiskPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

fn text(part: &str) -> String {
    format!("{}:{part}", part.len())
}

fn line(disk: &GuestDisk) -> String {
    let mode = if disk.writable { "rw" } else { "ro" };
    let place = match &disk.source {
        GuestDiskSource::File(path) => format!("file {}", text(path.as_str())),
        GuestDiskSource::Block(path) => format!("block {}", text(path.as_str())),
        GuestDiskSource::PoolVolume { pool, name } => {
            format!("volume {} {}", text(pool.as_str()), text(name.as_str()))
        }
        GuestDiskSource::Network => "network".to_owned(),
        GuestDiskSource::Other => "other".to_owned(),
    };
    format!("{place} {mode}")
}

#[cfg(test)]
mod tests;
