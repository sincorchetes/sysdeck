//! The profile of a mobile broadband connection (a SIM in a modem): the access point name
//! (APN) the operator asks for, the user and password it may want, the PIN of the SIM and
//! whether to stay off roaming.
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no service
//! of ours is involved. The password and the PIN are secrets: they are stored in the
//! profile (flags 0), never read back to be shown, and when a profile is edited an empty
//! one means "keep the one it has".

use std::collections::HashMap;

use zbus::{Connection, OwnedObjectPath, Proxy, Variant};

use crate::{
    behavior::{ProfileError, text},
    netconf::{
        Settings,
        client::{bus, proxy, settings_of, with_secrets},
    },
};

/// Longest APN, user, password and name taken, in characters.
pub const MAX_APN: usize = 100;
pub const MAX_TEXT: usize = 64;
/// The digits a SIM PIN has.
pub const PIN_LENGTH: std::ops::RangeInclusive<usize> = 4..=8;
/// Longest number to dial.
pub const MAX_NUMBER: usize = 32;

const SERVICE: &str = "org.freedesktop.NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";

/// What a mobile broadband profile says.
#[derive(Clone, PartialEq, Eq)]
pub struct GsmProfile {
    /// The name the profile is listed by.
    pub name: String,
    pub apn: String,
    pub username: String,
    /// `None` keeps the one the profile has (or has none, for a new one).
    pub password: Option<String>,
    /// `None` keeps the one the profile has (or has none, for a new one).
    pub pin: Option<String>,
    /// Do not connect when roaming on another operator's network.
    pub home_only: bool,
    /// The number to dial; empty leaves it to NetworkManager (`*99#`).
    pub number: String,
}

impl std::fmt::Debug for GsmProfile {
    /// What the profile is, never its password or PIN.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GsmProfile")
            .field("name", &self.name)
            .field("apn", &self.apn)
            .field("username", &self.username)
            .field("home_only", &self.home_only)
            .finish_non_exhaustive()
    }
}

/// Why a profile cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Name,
    Apn,
    Username,
    Password,
    Pin,
    Number,
}

pub type GsmError = ProfileError<Invalid>;

fn is_plain(text: &str, longest: usize) -> bool {
    text.chars().count() <= longest && !text.chars().any(char::is_control)
}

/// An APN is made of dotted labels: letters, digits, `-` and `.`; also `_` and `:` which
/// some operators use.
pub fn is_apn(apn: &str) -> bool {
    apn.chars().count() <= MAX_APN
        && apn
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
}

/// A SIM PIN: 4 to 8 digits.
pub fn is_pin(pin: &str) -> bool {
    PIN_LENGTH.contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// A number a modem dials: digits and the signs `*`, `#` and `+`.
pub fn is_number(number: &str) -> bool {
    number.chars().count() <= MAX_NUMBER
        && number
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '*' | '#' | '+'))
}

/// Checks a profile before anything is sent.
pub fn validate(profile: &GsmProfile) -> Result<(), Invalid> {
    if profile.name.is_empty() || !is_plain(&profile.name, MAX_TEXT) {
        return Err(Invalid::Name);
    }
    if !is_apn(&profile.apn) {
        return Err(Invalid::Apn);
    }
    if !is_plain(&profile.username, MAX_TEXT) {
        return Err(Invalid::Username);
    }
    if profile
        .password
        .as_deref()
        .is_some_and(|p| !is_plain(p, MAX_TEXT))
    {
        return Err(Invalid::Password);
    }
    if profile.pin.as_deref().is_some_and(|p| !is_pin(p)) {
        return Err(Invalid::Pin);
    }
    if !is_number(&profile.number) {
        return Err(Invalid::Number);
    }
    Ok(())
}

fn owned(value: Variant<'_>) -> zbus::OwnedVariant {
    value.try_to_owned().expect("an owned value")
}

/// The profile a mobile broadband connection is in `settings`, if it is one. The secrets
/// are not in what `GetSettings` gives, so `password` and `pin` are `None`.
pub fn read_profile(settings: &Settings) -> Option<GsmProfile> {
    if text(settings, "connection", "type")? != "gsm" {
        return None;
    }
    let gsm = settings.get("gsm")?;
    let get = |key: &str| text(settings, "gsm", key).unwrap_or("").to_owned();
    Some(GsmProfile {
        name: text(settings, "connection", "id").unwrap_or("").to_owned(),
        apn: get("apn"),
        username: get("username"),
        password: None,
        pin: None,
        home_only: gsm
            .get("home-only")
            .and_then(|v| v.downcast_ref::<bool>().ok())
            .unwrap_or(false),
        number: get("number"),
    })
}

/// Puts what the profile says in the `gsm` section (keeping the secrets it has when
/// `password` or `pin` is `None`), and its name in the `connection` section.
fn write_gsm(settings: &mut Settings, profile: &GsmProfile) {
    let gsm = settings.entry("gsm".into()).or_default();
    let mut put = |key: &str, value: Variant<'_>| {
        gsm.insert(key.into(), owned(value));
    };
    put("apn", Variant::from(profile.apn.clone()));
    put("home-only", Variant::from(profile.home_only));
    let mut set_or_remove = |key: &str, value: &str| {
        if value.is_empty() {
            gsm.remove(key);
        } else {
            gsm.insert(key.into(), owned(Variant::from(value.to_owned())));
        }
    };
    set_or_remove("username", &profile.username);
    set_or_remove("number", &profile.number);
    if let Some(password) = &profile.password {
        gsm.insert("password".into(), owned(Variant::from(password.clone())));
        // 0: the system keeps it in the profile, so nothing has to ask for it each time.
        gsm.insert("password-flags".into(), owned(Variant::from(0_u32)));
    }
    if let Some(pin) = &profile.pin {
        gsm.insert("pin".into(), owned(Variant::from(pin.clone())));
        gsm.insert("pin-flags".into(), owned(Variant::from(0_u32)));
    }
    let connection = settings.entry("connection".into()).or_default();
    connection.insert("id".into(), owned(Variant::from(profile.name.clone())));
}

/// The settings of a new profile: a mobile broadband connection that takes its addresses
/// from the network and never connects by itself.
pub fn new_settings(profile: &GsmProfile) -> Settings {
    let section = |pairs: Vec<(&str, Variant<'_>)>| {
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_owned(), owned(v)))
            .collect::<HashMap<_, _>>()
    };
    let mut settings = Settings::from([
        (
            "connection".to_owned(),
            section(vec![
                ("type", Variant::from("gsm".to_owned())),
                ("autoconnect", Variant::from(false)),
            ]),
        ),
        (
            "ipv4".to_owned(),
            section(vec![("method", Variant::from("auto".to_owned()))]),
        ),
        (
            "ipv6".to_owned(),
            section(vec![("method", Variant::from("auto".to_owned()))]),
        ),
    ]);
    write_gsm(&mut settings, profile);
    settings
}

/// What the profile holds now, without its secrets.
pub async fn read(connection: &Connection, profile: &str) -> Result<GsmProfile, GsmError> {
    let proxy = proxy(connection, profile).await?;
    read_profile(&settings_of(&proxy).await?).ok_or(GsmError::WrongKind)
}

/// Saves `profile` in the saved profile, leaving the rest of it (and the secrets it has,
/// when `password` or `pin` is `None`) as it is.
pub async fn save(
    connection: &Connection,
    path: &str,
    profile: &GsmProfile,
) -> Result<(), GsmError> {
    validate(profile).map_err(GsmError::Invalid)?;
    let proxy = proxy(connection, path).await?;
    let current = settings_of(&proxy).await?;
    if text(&current, "connection", "type") != Some("gsm") {
        return Err(GsmError::WrongKind);
    }
    let mut settings = with_secrets(&proxy, current).await?;
    write_gsm(&mut settings, profile);
    proxy
        .call::<_, _, ()>("Update", &(settings,))
        .await
        .map_err(|e| GsmError::from(bus(&e)))
}

/// Makes a new profile and says where it is saved.
pub async fn create(connection: &Connection, profile: &GsmProfile) -> Result<String, GsmError> {
    validate(profile).map_err(GsmError::Invalid)?;
    let settings = new_settings(profile);
    let proxy = Proxy::new(connection, SERVICE, SETTINGS_PATH, SETTINGS)
        .await
        .map_err(|e| GsmError::from(bus(&e)))?;
    let path: OwnedObjectPath = proxy
        .call("AddConnection", &(settings,))
        .await
        .map_err(|e| GsmError::from(bus(&e)))?;
    Ok(path.to_string())
}

#[cfg(test)]
mod tests;
