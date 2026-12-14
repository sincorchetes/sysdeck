//! What the monitor says of itself: its EDID, read from the property of its connector.

use smithay::reexports::drm::control::{Device, connector};
use sysdeck_color::{Display, parse_edid};

/// The most properties of a connector looked at: what the kernel says is not trusted either.
const MOST_PROPERTIES: usize = 128;

/// The EDID of the monitor, if it has one and it is well made.
pub fn display_of(card: &impl Device, info: &connector::Info) -> Option<Display> {
    let set = card.get_properties(info.handle()).ok()?;
    let (ids, values) = set.as_props_and_values();
    let blob = ids
        .iter()
        .zip(values)
        .take(MOST_PROPERTIES)
        .find_map(|(id, value)| {
            let property = card.get_property(*id).ok()?;
            (property.name().to_bytes() == b"EDID").then_some(*value)
        })?;
    parse_edid(&card.get_property_blob(blob).ok()?).ok()
}
