//! D-Bus and safety-denial error translation for `org.freedesktop.fwupd`.

use super::Trouble;
use crate::{model::clean, safety::Denial};

pub(super) fn denial_trouble(d: Denial) -> Trouble {
    let msg = match d {
        Denial::NeedsAcPower => "AC mains power is required before flashing firmware; aborted",
        Denial::LowBattery { .. } => "battery level dropped below fwupd threshold; aborted",
        _ => "device state no longer permits flashing; aborted",
    };
    Trouble::Other(msg.into())
}

pub(super) fn trouble(error: zbus::Error) -> Trouble {
    let missing = match &error {
        zbus::Error::FDO(e) => matches!(
            **e,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    };
    if missing {
        return Trouble::NoService;
    }
    match error {
        zbus::Error::MethodError(_, Some(msg), _) if !msg.is_empty() => Trouble::Other(clean(&msg)),
        other => {
            let text = other.to_string();
            let words = text.split_once(": ").map_or(text.as_str(), |(_, r)| r);
            Trouble::Other(clean(words))
        }
    }
}
