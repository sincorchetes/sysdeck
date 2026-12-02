//! How the settings look in a profile, in both directions. What NetworkManager sends is
//! untrusted: a value of the wrong type or out of range falls back to the default.

use zbus::Variant;

use super::{Band, MacMode, Metered, PRIORITY, PowerSave, WifiSettings, is_mac};
use crate::netconf::Settings;

fn text<'a>(settings: &'a Settings, section: &str, key: &str) -> Option<&'a str> {
    settings.get(section)?.get(key)?.downcast_ref::<&str>().ok()
}

/// The settings, or `None` when the profile is not a WiFi one.
pub fn read_settings(settings: &Settings) -> Option<WifiSettings> {
    if text(settings, "connection", "type")? != "802-11-wireless" {
        return None;
    }
    let connection = settings.get("connection")?;
    let wireless = settings.get("802-11-wireless")?;
    let priority = connection
        .get("autoconnect-priority")
        .and_then(|v| v.downcast_ref::<i32>().ok())
        .filter(|p| PRIORITY.contains(p))
        .unwrap_or(0);
    let metered = match connection
        .get("metered")
        .and_then(|v| v.downcast_ref::<i32>().ok())
    {
        Some(1) => Metered::Yes,
        Some(2) => Metered::No,
        _ => Metered::Unknown,
    };
    let mac = match text(settings, "802-11-wireless", "cloned-mac-address") {
        Some("permanent") => MacMode::Permanent,
        Some("preserve") => MacMode::Preserve,
        Some("random") => MacMode::Random,
        Some("stable") => MacMode::Stable,
        Some(other) if is_mac(other) => MacMode::Fixed(other.to_owned()),
        _ => MacMode::Default,
    };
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
        autoconnect: connection
            .get("autoconnect")
            .and_then(|v| v.downcast_ref::<bool>().ok())
            .unwrap_or(true),
        priority,
        metered,
        mac,
        bssid,
        band,
        power_save,
    })
}

fn owned(value: Variant<'_>) -> zbus::OwnedVariant {
    value.try_to_owned().expect("an owned value")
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
    let connection = profile.get_mut("connection")?;
    connection.insert(
        "autoconnect".into(),
        owned(Variant::from(settings.autoconnect)),
    );
    connection.insert(
        "autoconnect-priority".into(),
        owned(Variant::from(settings.priority)),
    );
    let metered: i32 = match settings.metered {
        Metered::Unknown => 0,
        Metered::Yes => 1,
        Metered::No => 2,
    };
    connection.insert("metered".into(), owned(Variant::from(metered)));
    let wireless = profile.entry("802-11-wireless".into()).or_default();
    let mut set = |key: &str, value: Option<Variant<'_>>| match value {
        Some(value) => wireless.insert(key.into(), owned(value)),
        None => wireless.remove(key),
    };
    let mac = match &settings.mac {
        MacMode::Default => None,
        MacMode::Permanent => Some("permanent"),
        MacMode::Preserve => Some("preserve"),
        MacMode::Random => Some("random"),
        MacMode::Stable => Some("stable"),
        MacMode::Fixed(fixed) => Some(fixed.as_str()),
    };
    set(
        "cloned-mac-address",
        mac.map(|m| Variant::from(m.to_owned())),
    );
    let bssid = (!settings.bssid.is_empty()).then(|| Variant::from(bytes_of(&settings.bssid)));
    set("bssid", bssid);
    let band = match settings.band {
        Band::Any => None,
        Band::A => Some("a"),
        Band::Bg => Some("bg"),
    };
    set("band", band.map(|b| Variant::from(b.to_owned())));
    let power: u32 = match settings.power_save {
        PowerSave::Default => 0,
        PowerSave::Ignore => 1,
        PowerSave::Disable => 2,
        PowerSave::Enable => 3,
    };
    set("powersave", (power != 0).then(|| Variant::from(power)));
    Some(profile)
}

#[cfg(test)]
mod tests;
