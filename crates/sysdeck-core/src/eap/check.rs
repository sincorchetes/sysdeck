//! What a login is checked against before anything is sent: the form checks it, and the code that
//! turns it into a profile checks it again.

use super::{Eap, Invalid, MAX_PATH, MAX_TEXT, Method};

/// The files of the authorities that the system trusts, as the distributions install them. One of
/// them given as "the file of the authority" is the system's trust under another name: any public
/// authority could have signed a certificate for a network of someone else, so it needs a domain
/// as the system's does (audit of 2026-12-30, S-15). With the files the links point at: Arch's
/// and openSUSE's extracted bundles, and NixOS's `/etc/static`.
const SYSTEM_BUNDLES: [&str; 10] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/ssl/certs/ca-bundle.crt",
    "/etc/ssl/cert.pem",
    "/etc/ssl/ca-bundle.pem",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/tls/cert.pem",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/ca-certificates/extracted/tls-ca-bundle.pem",
    "/var/lib/ca-certificates/ca-bundle.pem",
    "/etc/static/ssl/certs/ca-certificates.crt",
];

/// Free text: bounded, with nothing that could act on a terminal.
pub fn is_text(text: &str) -> bool {
    text.chars().count() <= MAX_TEXT && !text.chars().any(char::is_control)
}

/// A secret of a login: anything printable, up to the same bound.
pub fn is_secret(text: &str) -> bool {
    !text.is_empty() && is_text(text)
}

/// A file NetworkManager is pointed at: an absolute path, never read or copied by sysdeck,
/// with no control characters and no `..` that could lead somewhere else than it says.
pub fn is_path(path: &str) -> bool {
    path.starts_with('/')
        && path.chars().count() <= MAX_PATH
        && !path.chars().any(char::is_control)
        && !path.split('/').any(|part| part == "..")
}

fn path_or_empty(path: &str) -> bool {
    path.is_empty() || is_path(path)
}

/// What the name in the network's certificate must end with: a name of a host with two labels at
/// least, of letters, digits and `-`, none empty or longer than 63. One label (`org`) would let
/// the certificate of anyone under it pass (S-15).
pub fn is_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    domain.len() <= MAX_TEXT
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        })
}

/// Whether the network is checked against what the system trusts, under its own name or another.
/// The path is compared as the kernel reads it: `/etc/ssl//cert.pem` and `/etc/ssl/./cert.pem` are
/// that file too. A link of the user's to a bundle is not followed: sysdeck never looks at the file,
/// and the rule is there to catch a mistake, not to stop the user.
fn trusts_the_system(ca_certificate: &str) -> bool {
    let plain = plain_path(ca_certificate);
    ca_certificate.is_empty() || SYSTEM_BUNDLES.contains(&plain.as_str())
}

/// `path` without empty parts and `.`: the same file, written one way.
fn plain_path(path: &str) -> String {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .fold(String::new(), |plain, part| plain + "/" + part)
}

/// Checks a login before anything is sent.
pub fn validate(eap: &Eap) -> Result<(), Invalid> {
    if eap.identity.is_empty() || !is_text(&eap.identity) {
        return Err(Invalid::Identity);
    }
    if !is_text(&eap.anonymous_identity) {
        return Err(Invalid::Anonymous);
    }
    if eap.method.needs_password() && eap.password.is_none() {
        return Err(Invalid::Password);
    }
    if eap
        .inner
        .is_some_and(|inner| !eap.method.inner().contains(&inner))
        || (eap.method.has_phase2() && eap.inner.is_none())
    {
        return Err(Invalid::Inner);
    }
    if !path_or_empty(&eap.ca_certificate) {
        return Err(Invalid::CaPath);
    }
    if !eap.domain_suffix.is_empty() && !is_domain(&eap.domain_suffix) {
        return Err(Invalid::Domain);
    }
    // With the certificates of the system, any public authority could have signed a
    // certificate for a network of someone else: its name has to say whose it is.
    if trusts_the_system(&eap.ca_certificate) && eap.domain_suffix.is_empty() {
        return Err(Invalid::NoDomain);
    }
    if eap.method == Method::Tls {
        if !is_path(&eap.client_certificate) {
            return Err(Invalid::ClientCert);
        }
        if !is_path(&eap.private_key) {
            return Err(Invalid::PrivateKey);
        }
    }
    Ok(())
}
