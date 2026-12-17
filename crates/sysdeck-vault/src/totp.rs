//! One-time codes: HOTP (RFC 4226), TOTP (RFC 6238), the base32 that secrets are written in
//! (RFC 4648) and the `otpauth://totp/...` addresses that the services give. What is typed or
//! read is bounded and checked; the secret is wiped when dropped and `Debug` never shows it.

pub mod otpauth;

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use zeroize::Zeroizing;

/// The fewest and the most bytes of a secret that are taken. 128 bits is what is advised, and a
/// good number of services give 80.
pub const MIN_SECRET: usize = 10;
pub const MAX_SECRET: usize = 128;
pub const MIN_DIGITS: u32 = 6;
pub const MAX_DIGITS: u32 = 8;
pub const MIN_PERIOD: u64 = 15;
pub const MAX_PERIOD: u64 = 120;
/// Longest text of a secret in base32, and longest address.
pub const MAX_BASE32: usize = 512;
pub const MAX_URI: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The secret is not base32, or is too short or too long.
    Secret,
    Digits,
    Period,
    Algorithm,
    /// Not an `otpauth://totp/` address (a counter-based `hotp` is not taken).
    Address,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Totp {
    secret: Zeroizing<Vec<u8>>,
    pub algorithm: Algorithm,
    pub digits: u32,
    pub period: u64,
}

impl std::fmt::Debug for Totp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Totp({:?}, {} digits, {} s, <hidden>)",
            self.algorithm, self.digits, self.period
        )
    }
}

/// The bytes that `text` says in base32: capitals or not, with or without `=`, and with the
/// spaces and dashes that people put in to read it.
pub fn base32(text: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    if text.len() > MAX_BASE32 {
        return Err(Error::Secret);
    }
    let mut out = Zeroizing::new(Vec::new());
    let (mut bits, mut have) = (0_u32, 0_u32);
    for c in text.chars().filter(|c| !matches!(c, ' ' | '-' | '=')) {
        let value = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32,
            '2'..='7' => c as u32 - '2' as u32 + 26,
            _ => return Err(Error::Secret),
        };
        bits = (bits << 5) | value;
        have += 5;
        if have >= 8 {
            have -= 8;
            out.push(u8::try_from((bits >> have) & 0xff).map_err(|_| Error::Secret)?);
        }
    }
    Ok(out)
}

fn mac<M: Mac + KeyInit>(secret: &[u8], counter: u64) -> Vec<u8> {
    let mut mac = <M as KeyInit>::new_from_slice(secret).expect("a key of any length");
    mac.update(&counter.to_be_bytes());
    mac.finalize().into_bytes().to_vec()
}

impl Totp {
    pub fn new(
        secret: &[u8],
        algorithm: Algorithm,
        digits: u32,
        period: u64,
    ) -> Result<Self, Error> {
        if !(MIN_SECRET..=MAX_SECRET).contains(&secret.len()) {
            return Err(Error::Secret);
        }
        if !(MIN_DIGITS..=MAX_DIGITS).contains(&digits) {
            return Err(Error::Digits);
        }
        if !(MIN_PERIOD..=MAX_PERIOD).contains(&period) {
            return Err(Error::Period);
        }
        Ok(Self {
            secret: Zeroizing::new(secret.to_vec()),
            algorithm,
            digits,
            period,
        })
    }

    /// From a secret typed in base32, with the usual SHA-1, six digits and thirty seconds.
    pub fn from_base32(text: &str) -> Result<Self, Error> {
        Self::new(&base32(text)?, Algorithm::Sha1, 6, 30)
    }

    /// The secret, for the one place that has to give it back (`GetSecret` of the service).
    pub fn secret(&self) -> &[u8] {
        &self.secret
    }

    /// The code of `counter` (RFC 4226).
    pub fn hotp(&self, counter: u64) -> String {
        let digest = match self.algorithm {
            Algorithm::Sha1 => mac::<Hmac<Sha1>>(&self.secret, counter),
            Algorithm::Sha256 => mac::<Hmac<Sha256>>(&self.secret, counter),
            Algorithm::Sha512 => mac::<Hmac<Sha512>>(&self.secret, counter),
        };
        let at = usize::from(digest[digest.len() - 1] & 0x0f);
        let word = u32::from_be_bytes([digest[at], digest[at + 1], digest[at + 2], digest[at + 3]])
            & 0x7fff_ffff;
        let code = word % 10_u32.pow(self.digits);
        format!("{code:0width$}", width = self.digits as usize)
    }

    /// The code at `unix_seconds` (RFC 6238).
    pub fn code(&self, unix_seconds: u64) -> String {
        self.hotp(unix_seconds / self.period)
    }

    /// The seconds the code at `unix_seconds` still lasts, from 1 to the period.
    pub fn remaining(&self, unix_seconds: u64) -> u64 {
        self.period - unix_seconds % self.period
    }
}

#[cfg(test)]
mod boundary_tests;
#[cfg(test)]
mod tests;
