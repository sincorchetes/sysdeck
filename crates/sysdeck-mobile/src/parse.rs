//! Turns what NetworkManager and ModemManager answer into the panel's own model.
//!
//! Everything in the answer is untrusted: names come from the modem and the operator. So
//! text is cleaned, counts are bounded, and a property of the wrong type is left out,
//! never a panic.

use std::collections::HashMap;

use zbus::{ObjectPath, OwnedVariant, Variant};

use crate::model::{LinkState, Lock, Technology, clean};

pub type Properties = HashMap<String, OwnedVariant>;

const DEVICE_TYPE_MODEM: u32 = 8;
/// Every modem of ModemManager lives under here, and every SIM under its own tree; a path
/// outside is never sent a call.
pub const MODEM_PATH: &str = "/org/freedesktop/ModemManager1/Modem/";
pub const SIM_PATH: &str = "/org/freedesktop/ModemManager1/SIM/";

fn number<T>(properties: &Properties, name: &str) -> Option<T>
where
    T: for<'a> TryFrom<&'a Variant<'a>, Error = zbus::Error>,
{
    properties.get(name)?.downcast_ref::<T>().ok()
}

fn text<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    properties.get(name)?.downcast_ref::<&str>().ok()
}

/// A property that is an object path, or the empty string when it is not one.
pub fn path(properties: &Properties, name: &str) -> String {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .unwrap_or_default()
}

pub fn link_state(code: u32) -> LinkState {
    match code {
        30 | 110 | 120 => LinkState::Disconnected,
        40..=90 => LinkState::Connecting,
        100 => LinkState::Connected,
        _ => LinkState::Unavailable,
    }
}

/// What NetworkManager says of a device that is a modem.
pub struct Device {
    pub interface: String,
    /// Where ModemManager has the modem (`Udi` is its object path there).
    pub udi: String,
    pub state: LinkState,
}

/// The device, if it is a modem.
pub fn device(properties: &Properties) -> Option<Device> {
    if number::<u32>(properties, "DeviceType")? != DEVICE_TYPE_MODEM {
        return None;
    }
    Some(Device {
        interface: clean(text(properties, "Interface").unwrap_or("")),
        udi: text(properties, "Udi").unwrap_or("").to_owned(),
        state: link_state(number(properties, "State").unwrap_or(0)),
    })
}

/// What ModemManager says of a modem.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub signal: Option<u8>,
    pub technology: Option<Technology>,
    pub lock: Option<Lock>,
    pub sim: Option<String>,
    pub operator: Option<String>,
}

/// The access technologies a modem reports, as the best generation among them.
pub fn technology(bits: u32) -> Technology {
    const GSM: u32 = 0b11110 << 1;
    const UMTS: u32 = 0b11111 << 5;
    const LTE: u32 = (1 << 14) | (1 << 16) | (1 << 17);
    const NR: u32 = 1 << 15;
    if bits & NR != 0 {
        Technology::Nr
    } else if bits & LTE != 0 {
        Technology::Lte
    } else if bits & UMTS != 0 {
        Technology::Umts
    } else if bits & GSM != 0 {
        Technology::Gsm
    } else {
        Technology::Unknown
    }
}

pub fn lock(code: u32) -> Lock {
    match code {
        0 => Lock::Unknown,
        1 => Lock::None,
        2 => Lock::Pin,
        3 => Lock::Puk,
        _ => Lock::Other,
    }
}

/// What the `Modem` interface and the `Modem3gpp` one of ModemManager say.
pub fn info(modem: &Properties, threegpp: &Properties) -> Info {
    let name = [text(modem, "Manufacturer"), text(modem, "Model")]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let signal = modem
        .get("SignalQuality")
        .and_then(|v| <(u32, bool)>::try_from(v.try_clone().ok()?).ok())
        .map(|(percent, _)| u8::try_from(percent.min(100)).unwrap_or(100));
    let sim = path(modem, "Sim");
    Info {
        name: clean(&name),
        signal,
        technology: number::<u32>(modem, "AccessTechnologies").map(technology),
        lock: number::<u32>(modem, "UnlockRequired").map(lock),
        sim: (sim.starts_with(SIM_PATH)).then_some(sim),
        operator: text(threegpp, "OperatorName")
            .filter(|n| !n.is_empty())
            .map(clean),
    }
}

/// Where the IP configuration of a device is (`Ip4Config`), or empty when it has none.
pub fn ip_config_path(device: &Properties, property: &str) -> String {
    let found = path(device, property);
    if found == "/" { String::new() } else { found }
}

#[cfg(test)]
mod tests;
