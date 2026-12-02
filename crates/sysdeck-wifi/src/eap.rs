//! What a network that logs in (802.1X, "Enterprise") needs to be joined: how to log in
//! and what to check the network against. It is shared by the form that asks for it and
//! the code that turns it into a NetworkManager profile, which checks it again.

use crate::model::Secret;

/// Longest text of a field, in characters: a name, a domain.
pub const MAX_TEXT: usize = 256;
/// Longest path of a certificate or key file, in characters.
pub const MAX_PATH: usize = 1024;

/// The outer method of the login, which sets up the protected tunnel (or, for `Tls` and
/// `Pwd`, is the whole login).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Peap,
    Ttls,
    Tls,
    Pwd,
}

impl Method {
    pub const ALL: [Self; 4] = [Self::Peap, Self::Ttls, Self::Tls, Self::Pwd];

    /// How NetworkManager names it.
    pub fn nm_name(self) -> &'static str {
        match self {
            Self::Peap => "peap",
            Self::Ttls => "ttls",
            Self::Tls => "tls",
            Self::Pwd => "pwd",
        }
    }

    /// Whether it carries an inner authentication (phase 2) inside its tunnel.
    pub fn has_phase2(self) -> bool {
        matches!(self, Self::Peap | Self::Ttls)
    }

    /// Whether the user logs in with a password (the others, with a certificate).
    pub fn needs_password(self) -> bool {
        !matches!(self, Self::Tls)
    }

    /// The inner methods that make sense for it, the usual one first.
    pub fn inner(self) -> &'static [Inner] {
        match self {
            Self::Peap => &[Inner::MsChapV2, Inner::Gtc, Inner::Md5],
            Self::Ttls => &[Inner::MsChapV2, Inner::Pap, Inner::Chap, Inner::Gtc],
            Self::Tls | Self::Pwd => &[],
        }
    }
}

/// The authentication inside the tunnel of PEAP or TTLS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inner {
    MsChapV2,
    Gtc,
    Md5,
    Pap,
    Chap,
}

impl Inner {
    pub fn nm_name(self) -> &'static str {
        match self {
            Self::MsChapV2 => "mschapv2",
            Self::Gtc => "gtc",
            Self::Md5 => "md5",
            Self::Pap => "pap",
            Self::Chap => "chap",
        }
    }
}

/// Why a login cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Identity,
    Anonymous,
    Password,
    /// The inner method is not one that the outer one carries.
    Inner,
    CaPath,
    Domain,
    ClientCert,
    PrivateKey,
}

/// A login: everything optional is empty when it is not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eap {
    pub method: Method,
    pub inner: Option<Inner>,
    pub identity: String,
    pub anonymous_identity: String,
    pub password: Option<Secret>,
    /// The file of the certificate of the authority that signed the network's; empty
    /// means the certificates the system trusts.
    pub ca_certificate: String,
    /// What the name in the network's certificate must end with.
    pub domain_suffix: String,
    pub client_certificate: String,
    pub private_key: String,
    pub key_password: Option<Secret>,
}

impl Eap {
    pub fn new(method: Method) -> Self {
        Self {
            method,
            inner: method.inner().first().copied(),
            identity: String::new(),
            anonymous_identity: String::new(),
            password: None,
            ca_certificate: String::new(),
            domain_suffix: String::new(),
            client_certificate: String::new(),
            private_key: String::new(),
            key_password: None,
        }
    }
}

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
    if !is_text(&eap.domain_suffix) {
        return Err(Invalid::Domain);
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

#[cfg(test)]
mod tests;
