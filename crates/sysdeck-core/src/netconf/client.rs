//! Reading and saving the IPv4 settings of a profile over the system bus.
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no
//! service of ours is involved. Saving replaces the profile on disk; making the running
//! connection use it is the caller's to ask (activating the profile again).

use zbus::{Connection, ObjectPath, Proxy};

use super::{
    model::IpConfig,
    wire::{EditError, Settings, read_config, write_config},
};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
/// Every saved profile lives under here; a path outside it is never sent a call.
const PROFILES: &str = "/org/freedesktop/NetworkManager/Settings/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// The settings were refused, or the profile cannot be edited here.
    Edit(EditError),
    /// NetworkManager's own reason, or the name of its error.
    Bus(String),
}

pub(crate) fn bus(error: &zbus::Error) -> ClientError {
    let reason = match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    };
    ClientError::Bus(reason)
}

pub(crate) async fn proxy<'a>(
    connection: &'a Connection,
    profile: &str,
) -> Result<Proxy<'a>, ClientError> {
    let valid = ObjectPath::try_from(profile).map_err(|e| ClientError::Bus(e.to_string()))?;
    if !profile.starts_with(PROFILES) {
        return Err(ClientError::Bus(format!("not a saved profile: {profile}")));
    }
    Proxy::new(connection, SERVICE, valid.into_owned(), PROFILE)
        .await
        .map_err(|e| bus(&e))
}

pub(crate) async fn settings_of(proxy: &Proxy<'_>) -> Result<Settings, ClientError> {
    proxy.call("GetSettings", &()).await.map_err(|e| bus(&e))
}

/// Sections whose secrets NetworkManager keeps apart. `GetSettings` leaves them out and
/// `Update` replaces the whole profile, so they are read back and sent again: saving
/// without them would erase the password of a network.
const SECRET_SECTIONS: [&str; 5] = [
    "802-11-wireless-security",
    "802-1x",
    "vpn",
    "wireguard",
    "gsm",
];

/// The settings with the secrets of the sections that have them. If NetworkManager will
/// not give them, nothing is saved: a profile is never written with its password lost.
pub(crate) async fn with_secrets(
    proxy: &Proxy<'_>,
    mut settings: Settings,
) -> Result<Settings, ClientError> {
    for name in SECRET_SECTIONS {
        if !settings.contains_key(name) {
            continue;
        }
        let secrets: Settings = match proxy.call("GetSecrets", &(name,)).await {
            Ok(secrets) => secrets,
            // A VPN that has none yet (a new one with no password or login saved) is asked of
            // every agent and none has anything: that is no secret to carry, as long as the
            // profile does not say that it keeps one itself.
            Err(error) if name == "vpn" && is_no_secrets(&error) && keeps_none(&settings) => {
                continue;
            }
            Err(error) => return Err(bus(&error)),
        };
        if let Some(section) = secrets.into_iter().find(|(found, _)| found == name) {
            settings
                .entry(name.to_owned())
                .or_default()
                .extend(section.1);
        }
    }
    Ok(settings)
}

/// NetworkManager says that nobody had the secrets (its `NoSecrets`, "No agents were available").
fn is_no_secrets(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::MethodError(name, message, _) => {
            name.as_str().ends_with(".NoSecrets")
                || message
                    .as_deref()
                    .is_some_and(|text| text.contains("No agents were available"))
        }
        _ => false,
    }
}

/// Whether the VPN of these settings does not say that it keeps a secret in the profile: a
/// `*-flags` option of `0` is the plugin's way to say that the secret is the profile's own.
fn keeps_none(settings: &Settings) -> bool {
    let data = settings
        .get("vpn")
        .and_then(|section| section.get("data"))
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| std::collections::HashMap::<String, String>::try_from(value).ok())
        .unwrap_or_default();
    !data
        .iter()
        .any(|(key, value)| key.ends_with("-flags") && value == "0")
}

/// The IP settings the profile holds now.
pub async fn read(connection: &Connection, profile: &str) -> Result<IpConfig, ClientError> {
    let proxy = proxy(connection, profile).await?;
    Ok(read_config(&settings_of(&proxy).await?))
}

/// Saves `config` in the profile, leaving the rest of it as it is.
pub async fn save(
    connection: &Connection,
    profile: &str,
    config: &IpConfig,
) -> Result<(), ClientError> {
    let proxy = proxy(connection, profile).await?;
    let settings = write_config(settings_of(&proxy).await?, config).map_err(ClientError::Edit)?;
    let settings = with_secrets(&proxy, settings).await?;
    proxy
        .call::<_, _, ()>("Update", &(settings,))
        .await
        .map_err(|e| bus(&e))
}
