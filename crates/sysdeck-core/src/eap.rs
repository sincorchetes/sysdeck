//! What a connection that logs in (802.1X, "Enterprise") needs: how to log in
//! and what to check the network against. It is shared by the WiFi and wired panels, the
//! form that asks for it and the code that turns it into a NetworkManager profile, which
//! checks it again.

use zbus::Variant;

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

/// A password of a login. It never shows in `Debug`, so it cannot end up in a log or a
/// panic message.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    /// `None` unless it is something printable that is not empty and not too long.
    pub fn new(text: &str) -> Option<Self> {
        is_secret(text).then(|| Self(text.to_owned()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(..)")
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
    /// No file of an authority and no domain: any network with a certificate that the system
    /// trusts would pass for this one.
    NoDomain,
    ClientCert,
    PrivateKey,
    /// The user has no plain name, and a profile with their login has to be theirs alone.
    NoUser,
}

/// A login: everything optional is empty when it is not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eap {
    pub method: Method,
    pub inner: Option<Inner>,
    pub identity: String,
    pub anonymous_identity: String,
    pub password: Option<Password>,
    /// The file of the certificate of the authority that signed the network's; empty
    /// means the certificates the system trusts, and then `domain_suffix` is needed.
    pub ca_certificate: String,
    /// What the name in the network's certificate must end with.
    pub domain_suffix: String,
    pub client_certificate: String,
    pub private_key: String,
    pub key_password: Option<Password>,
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

/// A file as NetworkManager is told about it: its URI as bytes, ending in NUL.
fn file(path: &str) -> Variant<'static> {
    let mut bytes = format!("file://{path}").into_bytes();
    bytes.push(0);
    Variant::from(bytes)
}

fn word(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The settings of the `802-1x` section for a login, by name. The login is checked first:
/// what comes from a form is not trusted by the code that sends it.
pub fn login_values(login: &Eap) -> Result<Vec<(&'static str, Variant<'static>)>, Invalid> {
    validate(login)?;
    let mut values = vec![
        (
            "eap",
            Variant::from(vec![login.method.nm_name().to_owned()]),
        ),
        ("identity", word(&login.identity)),
    ];
    if !login.anonymous_identity.is_empty() {
        values.push(("anonymous-identity", word(&login.anonymous_identity)));
    }
    if let Some(inner) = login.inner {
        values.push(("phase2-auth", word(inner.nm_name())));
    }
    if let Some(password) = &login.password {
        values.push(("password", word(password.expose())));
        // 0: the system keeps it in the profile, so nothing has to ask for it each time.
        values.push(("password-flags", Variant::from(0_u32)));
    }
    if login.ca_certificate.is_empty() {
        values.push(("system-ca-certs", Variant::from(true)));
    } else {
        values.push(("ca-cert", file(&login.ca_certificate)));
    }
    if !login.domain_suffix.is_empty() {
        values.push(("domain-suffix-match", word(&login.domain_suffix)));
    }
    if login.method == Method::Tls {
        values.push(("client-cert", file(&login.client_certificate)));
        values.push(("private-key", file(&login.private_key)));
        if let Some(password) = &login.key_password {
            values.push(("private-key-password", word(password.expose())));
            values.push(("private-key-password-flags", Variant::from(0_u32)));
        }
    }
    Ok(values)
}

mod check;
mod save;

pub use check::{is_domain, is_path, is_secret, is_text, validate};
pub use save::{LoginError, of_user, own_user, plain_user, save_login, user_named};

#[cfg(test)]
mod tests;
