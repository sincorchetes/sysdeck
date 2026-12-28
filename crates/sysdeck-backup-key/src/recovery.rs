//! The recovery key: what lets a person open the repository when the machine, and the key sealed
//! to it, are gone. 25 random bytes written in Crockford's base32 (no `I`, `L`, `O` or `U`, so
//! nothing is read as a digit) are 40 characters, 200 bits, shown in 8 groups of 5 separated by
//! dashes and **exactly as shown it is the password of the second key of the repository**, so that
//! `restic` takes what is on the paper with nothing to change.
//!
//! The person confirms it by typing back two groups, which the machine chooses, and the groups are
//! compared once the way a person may have written them (case, spaces and the digits that look
//! like letters are forgiven).

use std::fmt;

use zeroize::Zeroizing;

use crate::{error::KeyError, random::RandomSource, secret::Secret};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const BYTES: usize = 25;
/// The number of groups, and so the positions that a challenge may ask for are `1..=GROUPS`.
pub const GROUPS: usize = 8;
const GROUP_LEN: usize = 5;

pub struct RecoveryKey(Zeroizing<String>);

impl RecoveryKey {
    pub fn generate(random: &mut impl RandomSource) -> Result<Self, KeyError> {
        let mut bytes = Zeroizing::new([0u8; BYTES]);
        random.fill(&mut bytes[..])?;
        Self::from_bytes(&bytes)
    }

    fn from_bytes(bytes: &[u8; BYTES]) -> Result<Self, KeyError> {
        let mut text = Zeroizing::new(String::with_capacity(GROUPS * (GROUP_LEN + 1)));
        // `have` is how many bits wait in `bits`: never more than 12, so no count here can be
        // more than it holds.
        let (mut bits, mut have) = (0u32, 0u32);
        let mut written = 0usize;
        for byte in bytes {
            bits = (bits << 8) | u32::from(*byte);
            have = have.saturating_add(8);
            while let Some(left) = have.checked_sub(5) {
                have = left;
                if written > 0 && written.is_multiple_of(GROUP_LEN) {
                    text.push('-');
                }
                text.push(character(bits >> have)?);
                written = written.saturating_add(1);
            }
            bits &= !(u32::MAX << have);
        }
        Ok(Self(text))
    }

    /// A key as a person wrote it: forgiven as above, and exactly 40 characters.
    pub fn parse(text: &str) -> Result<Self, KeyError> {
        let plain =
            normalize(text).ok_or(KeyError::Invalid("a recovery key is base32 characters"))?;
        if plain.len() != GROUPS * GROUP_LEN {
            return Err(KeyError::Invalid("a recovery key is 40 characters"));
        }
        let mut text = Zeroizing::new(String::with_capacity(GROUPS * (GROUP_LEN + 1)));
        for (n, group) in plain.as_bytes().chunks(GROUP_LEN).enumerate() {
            if n > 0 {
                text.push('-');
            }
            text.push_str(std::str::from_utf8(group).unwrap_or_default());
        }
        Ok(Self(text))
    }

    /// What is shown once, and what the second key of the repository is.
    pub fn shown(&self) -> &str {
        &self.0
    }

    /// The password of the second key, which is the text as it is shown.
    pub fn password(&self) -> Result<Secret, KeyError> {
        Secret::new(self.0.as_bytes().to_vec())
    }

    /// The group at a position counted from 1, if the key has one there.
    fn group(&self, position: usize) -> Option<&str> {
        self.0.split('-').nth(position.checked_sub(1)?)
    }
}

/// The character of the alphabet for the last five bits of `bits`.
fn character(bits: u32) -> Result<char, KeyError> {
    usize::try_from(bits & 0x1f)
        .ok()
        .and_then(|at| ALPHABET.get(at))
        .map(|byte| char::from(*byte))
        .ok_or(KeyError::Invalid("a base32 digit is 0 to 31"))
}

impl fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<hidden>")
    }
}

/// Upper case, no dashes or spaces, and `O`, `I` and `L` read as the digits they look like;
/// `None` for anything that is not in the alphabet (`U` included).
fn normalize(text: &str) -> Option<Zeroizing<String>> {
    let mut plain = Zeroizing::new(String::with_capacity(text.len()));
    for c in text.chars() {
        let c = match c.to_ascii_uppercase() {
            '-' | ' ' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        };
        if !c.is_ascii() || !ALPHABET.contains(&(c as u8)) {
            return None;
        }
        plain.push(c);
    }
    Some(plain)
}

/// Two groups of the key that the person is asked to type back, chosen by the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Challenge {
    first: usize,
    second: usize,
}

impl Challenge {
    /// Two different positions. A byte modulo 8 has no bias (256 is a multiple of 8), so a byte is
    /// a position, and the same position twice is drawn again.
    pub fn draw(random: &mut impl RandomSource) -> Result<Self, KeyError> {
        let mut pick = || -> Result<usize, KeyError> {
            let mut byte = [0u8; 1];
            random.fill(&mut byte)?;
            let [byte] = byte;
            // One more than a number under 8.
            Ok((usize::from(byte) % GROUPS).saturating_add(1))
        };
        let first = pick()?;
        let mut second = pick()?;
        while second == first {
            second = pick()?;
        }
        Ok(Self {
            first: first.min(second),
            second: first.max(second),
        })
    }

    /// The positions to ask for, 1-based and in order.
    pub fn positions(&self) -> (usize, usize) {
        (self.first, self.second)
    }

    /// Whether what was typed for each position is that group of this key.
    pub fn verify(&self, key: &RecoveryKey, first: &str, second: &str) -> bool {
        let one = key
            .group(self.first)
            .is_some_and(|group| same(group, first));
        let two = key
            .group(self.second)
            .is_some_and(|group| same(group, second));
        one & two
    }
}

/// A group, compared in the same time whatever is wrong with it.
fn same(group: &str, typed: &str) -> bool {
    let Some(typed) = normalize(typed) else {
        return false;
    };
    let (a, b) = (group.as_bytes(), typed.as_bytes());
    let mut difference = usize::from(a.len() != b.len());
    for (x, y) in a.iter().zip(b) {
        difference |= usize::from(x ^ y);
    }
    difference == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bytes_of_the_key_are_the_first_characters_of_the_alphabet() {
        // 0b00000_00001_00010_00011_00100_00101_00110_00111 is 0 1 2 3 4 5 6 7.
        let mut bytes = [0u8; BYTES];
        bytes[..5].copy_from_slice(&[0x00, 0x44, 0x32, 0x14, 0xC7]);
        assert_eq!(
            RecoveryKey::from_bytes(&bytes).unwrap().shown(),
            "01234-56700-00000-00000-00000-00000-00000-00000"
        );
        assert_eq!(
            RecoveryKey::from_bytes(&[0xFF; BYTES]).unwrap().shown(),
            "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ"
        );
    }
}
