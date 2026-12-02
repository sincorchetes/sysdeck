//! Turns what the bus answers into the panel's model. Everything in an answer is untrusted:
//! a program names its own hold, a battery names its own model, so names are cleaned, the
//! numbers are kept inside what they can mean, and a property of the wrong type is left out,
//! never a panic.

use std::collections::HashMap;

use zbus::OwnedVariant;

use crate::model::{Battery, Charge, Hold, MAX_BATTERIES, MAX_HOLDS, MAX_PROFILES, Profile, clean};

pub type Properties = HashMap<String, OwnedVariant>;

fn text(properties: &Properties, name: &str) -> Option<String> {
    properties.get(name)?.downcast_ref::<&str>().ok().map(clean)
}

/// A profile name is what is sent back to the daemon: lowercase letters and `-`, short.
pub fn is_profile_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 32 && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

/// The profiles the daemon offers, those with a usable name, at most `MAX_PROFILES`.
pub fn profiles(raw: &[Properties]) -> Vec<Profile> {
    raw.iter()
        .filter_map(|p| {
            let name = text(p, "Profile").filter(|n| is_profile_name(n))?;
            Some(Profile {
                name,
                driver: text(p, "Driver").unwrap_or_default(),
            })
        })
        .take(MAX_PROFILES)
        .collect()
}

pub fn holds(raw: &[Properties]) -> Vec<Hold> {
    raw.iter()
        .take(MAX_HOLDS)
        .map(|p| Hold {
            profile: text(p, "Profile").unwrap_or_default(),
            application: text(p, "ApplicationId").unwrap_or_default(),
            reason: text(p, "Reason").unwrap_or_default(),
        })
        .collect()
}

/// What UPower calls a state of charge.
pub fn charge(state: u32) -> Charge {
    match state {
        1 | 5 => Charge::Charging,
        2 | 6 => Charge::Discharging,
        3 => Charge::Empty,
        4 => Charge::Full,
        _ => Charge::Unknown,
    }
}

fn float(properties: &Properties, name: &str) -> Option<f64> {
    properties
        .get(name)?
        .downcast_ref::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

fn percent(value: f64) -> u8 {
    // Rounded and kept between 0 and 100, whatever the battery claims.
    value.round().clamp(0.0, 100.0) as u8
}

/// The battery a UPower device is, if it is one that is there.
pub fn battery(properties: &Properties) -> Option<Battery> {
    let kind = properties.get("Type")?.downcast_ref::<u32>().ok()?;
    let present = properties
        .get("IsPresent")
        .and_then(|v| v.downcast_ref::<bool>().ok())
        .unwrap_or(false);
    if kind != 2 || !present {
        return None;
    }
    let seconds = |name: &str| {
        properties
            .get(name)
            .and_then(|v| v.downcast_ref::<i64>().ok())
            .filter(|s| *s > 0)
            .and_then(|s| u32::try_from(s / 60).ok())
    };
    let state = properties
        .get("State")
        .and_then(|v| v.downcast_ref::<u32>().ok())
        .unwrap_or(0);
    let minutes = match charge(state) {
        Charge::Charging => seconds("TimeToFull"),
        Charge::Discharging => seconds("TimeToEmpty"),
        _ => None,
    };
    Some(Battery {
        model: text(properties, "Model").unwrap_or_default(),
        percentage: percent(float(properties, "Percentage").unwrap_or(0.0)),
        charge: charge(state),
        minutes,
        milliwatts: float(properties, "EnergyRate")
            .filter(|w| *w > 0.0 && *w < 10_000.0)
            .map(|w| (w * 1000.0).round() as u32),
        health: float(properties, "Capacity").map(percent),
    })
}

/// The batteries among the devices, at most `MAX_BATTERIES`.
pub fn batteries(devices: &[Properties]) -> Vec<Battery> {
    devices
        .iter()
        .filter_map(battery)
        .take(MAX_BATTERIES)
        .collect()
}

#[cfg(test)]
mod tests;
