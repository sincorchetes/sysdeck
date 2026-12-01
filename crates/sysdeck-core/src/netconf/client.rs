//! Reading and saving the IPv4 settings of a profile over the system bus.
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no
//! service of ours is involved. Saving replaces the profile on disk; making the running
//! connection use it is the caller's to ask (activating the profile again).

use zbus::{Connection, ObjectPath, Proxy};

use super::{
    model::Ipv4Settings,
    wire::{EditError, Settings, read_ipv4, write_ipv4},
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

fn bus(error: &zbus::Error) -> ClientError {
    let reason = match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    };
    ClientError::Bus(reason)
}

async fn proxy<'a>(connection: &'a Connection, profile: &str) -> Result<Proxy<'a>, ClientError> {
    let valid = ObjectPath::try_from(profile).map_err(|e| ClientError::Bus(e.to_string()))?;
    if !profile.starts_with(PROFILES) {
        return Err(ClientError::Bus(format!("not a saved profile: {profile}")));
    }
    Proxy::new(connection, SERVICE, valid.into_owned(), PROFILE)
        .await
        .map_err(|e| bus(&e))
}

async fn settings_of(proxy: &Proxy<'_>) -> Result<Settings, ClientError> {
    proxy.call("GetSettings", &()).await.map_err(|e| bus(&e))
}

/// The IPv4 settings the profile holds now.
pub async fn read(connection: &Connection, profile: &str) -> Result<Ipv4Settings, ClientError> {
    let proxy = proxy(connection, profile).await?;
    Ok(read_ipv4(&settings_of(&proxy).await?))
}

/// Saves `ipv4` in the profile, leaving the rest of it as it is.
pub async fn save(
    connection: &Connection,
    profile: &str,
    ipv4: &Ipv4Settings,
) -> Result<(), ClientError> {
    let proxy = proxy(connection, profile).await?;
    let settings = write_ipv4(settings_of(&proxy).await?, ipv4).map_err(ClientError::Edit)?;
    proxy
        .call::<_, _, ()>("Update", &(settings,))
        .await
        .map_err(|e| bus(&e))
}
