//! The `otpauth://totp/Issuer:account?secret=...&issuer=...&algorithm=...&digits=...&period=...`
//! addresses that services give for their one-time codes, read with the same limits as a secret
//! that is typed. `hotp` (a counter) is not taken.

use super::{Algorithm, Error, MAX_URI, Totp, base32};

/// Who the code is for: the service and the account, as the address says them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Label {
    pub issuer: String,
    pub account: String,
}

const MAX_LABEL: usize = 128;

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LABEL)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `text` with its `%XX` read. A `%` that is not followed by two hex digits is an error, and so is
/// what comes out if it is not text.
fn percent(text: &str) -> Result<String, Error> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let pair = text.get(at + 1..at + 3).ok_or(Error::Address)?;
            out.push(u8::from_str_radix(pair, 16).map_err(|_| Error::Address)?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).map_err(|_| Error::Address)
}

fn algorithm(text: &str) -> Result<Algorithm, Error> {
    match text.to_ascii_uppercase().as_str() {
        "SHA1" => Ok(Algorithm::Sha1),
        "SHA256" => Ok(Algorithm::Sha256),
        "SHA512" => Ok(Algorithm::Sha512),
        _ => Err(Error::Algorithm),
    }
}

/// The code and the label that an address makes.
pub fn parse(uri: &str) -> Result<(Totp, Label), Error> {
    if uri.len() > MAX_URI {
        return Err(Error::Address);
    }
    let lower = uri.get(..15).map(str::to_ascii_lowercase);
    if lower.as_deref() != Some("otpauth://totp/") {
        return Err(Error::Address);
    }
    let rest = &uri[15..];
    let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
    let label = percent(label)?;
    let (mut issuer, account) = match label.split_once(':') {
        Some((issuer, account)) => (clean(issuer), clean(account)),
        None => (String::new(), clean(&label)),
    };

    let (mut secret, mut digits, mut period, mut algo) = (None, 6, 30, Algorithm::Sha1);
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = percent(value)?;
        match name {
            "secret" if secret.is_some() => return Err(Error::Address),
            "secret" => secret = Some(base32(&value)?),
            "issuer" => issuer = clean(&value),
            "algorithm" => algo = algorithm(&value)?,
            "digits" => digits = value.parse().map_err(|_| Error::Digits)?,
            "period" => period = value.parse().map_err(|_| Error::Period)?,
            _ => {}
        }
    }
    let secret = secret.ok_or(Error::Secret)?;
    Ok((
        Totp::new(&secret, algo, digits, period)?,
        Label { issuer, account },
    ))
}
