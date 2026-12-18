//! Sharing this machine's connection through a hotspot of its own, and asking whether the
//! internet is reachable.

use super::{
    connect::{NewProfile, Section},
    *,
};
use crate::model::{HOTSPOT_ID, HotspotBand};
use rust_i18n::t;

const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
/// Longest name WiFi allows, in bytes.
const MAX_SSID: usize = 32;

impl NetworkManager {
    /// Whether the hotspot of this machine is up, from the active connections.
    pub(super) async fn hotspot_up(&self, manager: &Properties) -> bool {
        for path in parse::paths(manager, "ActiveConnections", parse::MAX_ACTIVE) {
            if let Ok(active) = self.all(&path, ACTIVE).await
                && parse::is_hotspot(&active)
            {
                return true;
            }
        }
        false
    }

    /// Makes the hotspot with what was asked and brings it up. An old one is deleted first
    /// so that its name and password are the new ones; it is never brought up by itself.
    pub(super) async fn start_hotspot(
        &self,
        interface: &str,
        name: &str,
        security: Security,
        password: &Secret,
        band: HotspotBand,
    ) -> Result<(), String> {
        let profile = hotspot_profile(name, security, password, band)?;
        self.delete_hotspots().await?;
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.add_and_activate(profile, interface, any).await
    }

    /// Deletes the profiles of a hotspot of this machine, which are found by their name.
    async fn delete_hotspots(&self) -> Result<(), String> {
        let paths = self.profile_paths().await.map_err(|e| describe(&e))?;
        for path in paths.iter().take(parse::MAX_PROFILES) {
            let Ok(settings) = self.settings_of(path.as_str()).await else {
                continue;
            };
            if parse::profile_id(&settings) == Some(HOTSPOT_ID)
                && let Some(uuid) = parse::profile_uuid(&settings)
            {
                self.forget(path.as_str(), &uuid).await?;
            }
        }
        Ok(())
    }

    /// Asks NetworkManager to check now whether the internet is reachable. What it finds
    /// shows in the next reading: it announces the change.
    pub(super) async fn check_connectivity(&self) -> Result<(), String> {
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, u32>("CheckConnectivity", &())
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }
}

fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The settings of a hotspot: an access point that is always protected (an open hotspot
/// would hand the connection to anyone), shares the connection and never starts by itself.
pub(super) fn hotspot_profile(
    name: &str,
    security: Security,
    password: &Secret,
    band: HotspotBand,
) -> Result<NewProfile, String> {
    let key_management = match security {
        Security::Wpa2 => "wpa-psk",
        Security::Wpa3 => "sae",
        _ => return Err(t!("hotspot_security").into_owned()),
    };
    if name.is_empty() || name.len() > MAX_SSID || name.chars().any(char::is_control) {
        return Err(t!("hotspot_bad_name").into_owned());
    }
    let band = match band {
        HotspotBand::Ghz24 => "bg",
        HotspotBand::Ghz5 => "a",
    };
    let list = |value: &str| Variant::from(vec![value.to_owned()]);
    Ok(NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(HOTSPOT_ID)),
                ("type", text("802-11-wireless")),
                ("autoconnect", Variant::from(false)),
            ]),
        ),
        (
            "802-11-wireless",
            Section::from([
                ("ssid", Variant::from(name.as_bytes().to_vec())),
                ("mode", text("ap")),
                ("band", text(band)),
            ]),
        ),
        (
            "802-11-wireless-security",
            Section::from([
                ("key-mgmt", text(key_management)),
                ("psk", text(password.expose())),
                ("proto", list("rsn")),
                ("pairwise", list("ccmp")),
                ("group", list("ccmp")),
            ]),
        ),
        ("ipv4", Section::from([("method", text("shared"))])),
        ("ipv6", Section::from([("method", text("ignore"))])),
    ]))
}
