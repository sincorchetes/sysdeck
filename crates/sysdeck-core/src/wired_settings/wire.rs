//! How the settings look in a profile, in both directions. What NetworkManager sends is
//! untrusted: a value of the wrong type or out of range falls back to the default.

use zbus::Variant;

use super::{MTU, Negotiation, SPEEDS, WakeOnLan, WiredSettings};
use crate::{
    behavior::{read_connection, read_mac, set, text, write_connection, write_mac},
    netconf::Settings,
};

const SECTION: &str = "802-3-ethernet";
/// `wake-on-lan` values of NetworkManager that have a name here.
const WOL_DEFAULT: u32 = 0x1;
const WOL_IGNORE: u32 = 0x8000;
const WOL_OFF: u32 = 0;
const WOL_MAGIC: u32 = 0x40;
/// PHY, unicast, multicast, broadcast, ARP and magic packet together.
const WOL_ANY: u32 = 0x7E;

fn number(settings: &Settings, key: &str) -> Option<u32> {
    settings.get(SECTION)?.get(key)?.downcast_ref::<u32>().ok()
}

fn wake_on_lan(code: Option<u32>) -> WakeOnLan {
    match code {
        None | Some(WOL_DEFAULT) => WakeOnLan::Default,
        Some(WOL_IGNORE) => WakeOnLan::Ignore,
        Some(WOL_OFF) => WakeOnLan::Off,
        Some(WOL_MAGIC) => WakeOnLan::Magic,
        Some(WOL_ANY) => WakeOnLan::Any,
        Some(other) => WakeOnLan::Custom(other),
    }
}

fn negotiation(settings: &Settings) -> Negotiation {
    let speed = number(settings, "speed").filter(|s| SPEEDS.contains(s));
    let duplex = text(settings, SECTION, "duplex");
    let auto = settings
        .get(SECTION)
        .and_then(|s| s.get("auto-negotiate")?.downcast_ref::<bool>().ok());
    match (speed, duplex, auto) {
        (Some(speed), Some("full" | "half"), _) => Negotiation::Fixed {
            speed,
            full_duplex: duplex == Some("full"),
        },
        (_, _, Some(true)) => Negotiation::Auto,
        _ => Negotiation::Default,
    }
}

/// The settings, or `None` when the profile is not a wired one.
pub fn read_settings(settings: &Settings) -> Option<WiredSettings> {
    if text(settings, "connection", "type")? != SECTION {
        return None;
    }
    let (autoconnect, priority, metered) = read_connection(settings.get("connection")?);
    Some(WiredSettings {
        autoconnect,
        priority,
        metered,
        mac: read_mac(settings, SECTION),
        mtu: number(settings, "mtu")
            .filter(|m| MTU.contains(m))
            .unwrap_or(0),
        negotiation: negotiation(settings),
        wake_on_lan: wake_on_lan(number(settings, "wake-on-lan")),
    })
}

/// The profile with these settings in place of its own; what is not set is taken out so
/// that NetworkManager's default applies. `None` when it is not a wired profile.
pub fn write_settings(mut profile: Settings, settings: &WiredSettings) -> Option<Settings> {
    if text(&profile, "connection", "type")? != SECTION {
        return None;
    }
    write_connection(
        profile.get_mut("connection")?,
        settings.autoconnect,
        settings.priority,
        settings.metered,
    );
    let wired = profile.entry(SECTION.into()).or_default();
    write_mac(wired, &settings.mac);
    set(
        wired,
        "mtu",
        (settings.mtu != 0).then(|| Variant::from(settings.mtu)),
    );
    let (auto, speed, duplex) = match settings.negotiation {
        Negotiation::Default => (None, None, None),
        Negotiation::Auto => (Some(true), None, None),
        Negotiation::Fixed { speed, full_duplex } => (
            Some(false),
            Some(speed),
            Some(if full_duplex { "full" } else { "half" }),
        ),
    };
    set(wired, "auto-negotiate", auto.map(Variant::from));
    set(wired, "speed", speed.map(Variant::from));
    set(wired, "duplex", duplex.map(|d| Variant::from(d.to_owned())));
    let code = match settings.wake_on_lan {
        WakeOnLan::Default => None,
        WakeOnLan::Ignore => Some(WOL_IGNORE),
        WakeOnLan::Off => Some(WOL_OFF),
        WakeOnLan::Magic => Some(WOL_MAGIC),
        WakeOnLan::Any => Some(WOL_ANY),
        WakeOnLan::Custom(code) => Some(code),
    };
    set(wired, "wake-on-lan", code.map(Variant::from));
    Some(profile)
}

#[cfg(test)]
mod tests;
