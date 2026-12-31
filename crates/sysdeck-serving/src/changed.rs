//! Which properties a `PropertiesChanged` signal says changed, so that a program that follows
//! an object wakes up to read it again only for what it shows or acts on.

use std::collections::HashMap;

use zbus::{Message, OwnedVariant};

/// The body of `org.freedesktop.DBus.Properties.PropertiesChanged`: the interface, the new
/// values and the names of those that changed with no value given.
type Body = (String, HashMap<String, OwnedVariant>, Vec<String>);

/// Whether `signal` says that one of `names` changed. A body that cannot be understood counts
/// as a change: reading once too often is safe, missing a change is not.
pub fn touches(signal: &Message, names: &[&str]) -> bool {
    let Ok((_, changed, invalidated)) = signal.body().deserialize::<Body>() else {
        return true;
    };
    changed
        .keys()
        .chain(&invalidated)
        .any(|name| names.contains(&name.as_str()))
}

#[cfg(test)]
mod tests {
    use zbus::Variant;

    use super::*;

    const NAMES: [&str; 2] = ["IsPresent", "Percentage"];

    fn signal() -> zbus::message::Builder<'static> {
        Message::signal(
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
        )
    }

    fn changed(names: &[&str], invalidated: &[&str]) -> Message {
        let values: HashMap<&str, Variant<'_>> =
            names.iter().map(|n| (*n, Variant::from(1.0))).collect();
        signal()
            .build(&("org.freedesktop.UPower.Device", values, invalidated))
            .unwrap()
    }

    #[test]
    fn a_name_among_the_new_values_or_the_invalidated_ones_is_a_change() {
        assert!(touches(&changed(&["Energy", "Percentage"], &[]), &NAMES));
        assert!(touches(&changed(&["IsPresent"], &[]), &NAMES));
        assert!(touches(&changed(&[], &["Percentage"]), &NAMES));
    }

    #[test]
    fn other_names_are_not() {
        let every_few_seconds = ["Energy", "EnergyRate", "TimeToEmpty", "Voltage"];
        assert!(!touches(
            &changed(&every_few_seconds, &["TimeToFull"]),
            &NAMES
        ));
        assert!(!touches(&changed(&[], &[]), &NAMES));
    }

    #[test]
    fn a_body_that_cannot_be_understood_is_a_change() {
        assert!(touches(&signal().build(&(7_u32,)).unwrap(), &NAMES));
    }
}
