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
        Ok(Self::from_bytes(&bytes))
    }

    fn from_bytes(bytes: &[u8; BYTES]) -> Self {
        let mut text = Zeroizing::new(String::with_capacity(GROUPS * (GROUP_LEN + 1)));
        let (mut bits, mut have) = (0u32, 0u32);
        let mut written = 0;
        for byte in bytes {
            bits = (bits << 8) | u32::from(*byte);
            have += 8;
            while have >= 5 {
                have -= 5;
                if written > 0 && written % GROUP_LEN == 0 {
                    text.push('-');
                }
                text.push(char::from(ALPHABET[((bits >> have) & 0x1f) as usize]));
                written += 1;
            }
            bits &= (1 << have) - 1;
        }
        Self(text)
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

    fn group(&self, position: usize) -> &str {
        let start = (position - 1) * (GROUP_LEN + 1);
        &self.0[start..start + GROUP_LEN]
    }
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
            Ok(usize::from(byte[0]) % GROUPS + 1)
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
        let one = same(key.group(self.first), first);
        let two = same(key.group(self.second), second);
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
            RecoveryKey::from_bytes(&bytes).shown(),
            "01234-56700-00000-00000-00000-00000-00000-00000"
        );
        assert_eq!(
            RecoveryKey::from_bytes(&[0xFF; BYTES]).shown(),
            "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ-ZZZZZ"
        );
    }
}
