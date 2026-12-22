//! `<run id>.frozen`, the journal of the unit that freezes guests: which machines **may be frozen**
//! right now. It is written before each freeze and rewritten after each thaw, in the folder of the
//! unit itself (not in the `.state` of the unit of LVM, whose reader refuses what it does not know).
//!
//! ```text
//! frozen=5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11
//! ```
//!
//! A forged or old file costs a thaw, which is not an error for a guest that is not frozen.

use crate::{
    codec::{CodecError, plain, uuid, wrong},
    wanted::MAX_DOMAINS,
};
use sysdeck_libvirt::DomainUuid;

/// 64 lines of 43 bytes.
pub const MAX_FROZEN_BYTES: usize = 4096;

pub fn render_frozen(machines: &[DomainUuid]) -> String {
    machines
        .iter()
        .map(|uuid| format!("frozen={uuid}\n"))
        .collect()
}

pub fn parse_frozen(text: &str) -> Result<Vec<DomainUuid>, CodecError> {
    plain(text, MAX_FROZEN_BYTES)?;
    let mut machines: Vec<DomainUuid> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let word = line
            .strip_prefix("frozen=")
            .ok_or_else(|| wrong(number, "frozen=<uuid>"))?;
        let uuid = uuid(word).ok_or_else(|| wrong(number, "a uuid in lower case"))?;
        if machines.contains(&uuid) {
            return Err(wrong(number, "a machine twice"));
        }
        if machines.len() == MAX_DOMAINS {
            return Err(CodecError::TooManyLines);
        }
        machines.push(uuid);
    }
    Ok(machines)
}

#[cfg(test)]
mod tests;
