//! How the settings look in a profile, in both directions. What NetworkManager sends is
//! untrusted: a value of the wrong type or out of range falls back to the default.

use zbus::Variant;

use super::{Band, PowerSave, WifiSettings, is_mac};
use crate::{
    behavior::{read_connection, read_mac, set, text, write_connection, write_mac},
    netconf::Settings,
};

/// The settings, or `None` when the profile is not a WiFi one.
pub fn read_settings(settings: &Settings) -> Option<WifiSettings> {
    if text(settings, "connection", "type")? != "802-11-wireless" {
        return None;
    }
    let (autoconnect, priority, metered) = read_connection(settings.get("connection")?);
    let wireless = settings.get("802-11-wireless")?;
    let bssid = wireless
        .get("bssid")
        .and_then(|v| v.downcast_ref::<zbus::Array>().ok())
        .map(|array| {
            array
                .iter()
                .filter_map(|b| b.downcast_ref::<u8>().ok())
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(":")
        })
        .filter(|found| is_mac(found))
        .unwrap_or_default();
    let band = match text(settings, "802-11-wireless", "band") {
        Some("a") => Band::A,
        Some("bg") => Band::Bg,
        _ => Band::Any,
    };
    let power_save = match wireless
        .get("powersave")
        .and_then(|v| v.downcast_ref::<u32>().ok())
    {
        Some(1) => PowerSave::Ignore,
        Some(2) => PowerSave::Disable,
        Some(3) => PowerSave::Enable,
        _ => PowerSave::Default,
    };
    Some(WifiSettings {
        autoconnect,
        priority,
        metered,
        mac: read_mac(settings, "802-11-wireless"),
        bssid,
        band,
        power_save,
    })
}

fn bytes_of(mac: &str) -> Vec<u8> {
    mac.split(':')
        .filter_map(|part| u8::from_str_radix(part, 16).ok())
        .collect()
}

/// The profile with these settings in place of its own; what is not set is taken out so
/// that NetworkManager's default applies. `None` when it is not a WiFi profile.
pub fn write_settings(mut profile: Settings, settings: &WifiSettings) -> Option<Settings> {
    if text(&profile, "connection", "type")? != "802-11-wireless" {
        return None;
    }
    write_connection(
        profile.get_mut("connection")?,
        settings.autoconnect,
        settings.priority,
        settings.metered,
    );
    let wireless = profile.entry("802-11-wireless".into()).or_default();
    write_mac(wireless, &settings.mac);
    let bssid = (!settings.bssid.is_empty()).then(|| Variant::from(bytes_of(&settings.bssid)));
    set(wireless, "bssid", bssid);
    let band = match settings.band {
        Band::Any => None,
        Band::A => Some("a"),
        Band::Bg => Some("bg"),
    };
    set(wireless, "band", band.map(|b| Variant::from(b.to_owned())));
    let power: u32 = match settings.power_save {
        PowerSave::Default => 0,
        PowerSave::Ignore => 1,
        PowerSave::Disable => 2,
        PowerSave::Enable => 3,
    };
    set(
        wireless,
        "powersave",
        (power != 0).then(|| Variant::from(power)),
    );
    Some(profile)
}

#[cfg(test)]
mod tests;
