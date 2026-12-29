//! What a connection that logs in (802.1X, "Enterprise") needs: how to log in
//! and what to check the network against. It is shared by the WiFi and wired panels, the
//! form that asks for it and the code that turns it into a NetworkManager profile, which
//! checks it again.

use zbus::{Connection, Variant};

use crate::{
    behavior::{ProfileError, text},
    netconf::client::{bus, proxy, settings_of, with_secrets},
};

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
    // With the certificates of the system, any public authority could have signed a
    // certificate for a network of someone else: its name has to say whose it is.
    if eap.ca_certificate.is_empty() && eap.domain_suffix.is_empty() {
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

/// Why the login of a profile cannot be saved.
pub type LoginError = ProfileError<Invalid>;

/// Makes the saved wired profile log in with `login`, replacing any login it had and
/// leaving the rest of it (and the secrets of its other sections) as it is.
pub async fn save_login(
    connection: &Connection,
    profile: &str,
    login: &Eap,
) -> Result<(), LoginError> {
    let values = login_values(login).map_err(LoginError::Invalid)?;
    let proxy = proxy(connection, profile).await?;
    let current = settings_of(&proxy).await?;
    if text(&current, "connection", "type") != Some("802-3-ethernet") {
        return Err(LoginError::WrongKind);
    }
    // The secrets of the old login are not wanted back: the new section carries its own.
    let mut settings = with_secrets(&proxy, current).await?;
    let mut section = std::collections::HashMap::new();
    for (key, value) in values {
        let owned = value
            .try_to_owned()
            .map_err(|e| LoginError::Bus(e.to_string()))?;
        section.insert(key.to_owned(), owned);
    }
    settings.insert("802-1x".into(), section);
    proxy
        .call::<_, _, ()>("Update", &(settings,))
        .await
        .map_err(|e| LoginError::from(bus(&e)))
}
#[cfg(test)]
mod tests;
