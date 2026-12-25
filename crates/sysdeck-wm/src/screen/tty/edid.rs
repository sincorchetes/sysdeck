//! What the monitor says of itself: its EDID, read from the property of its connector.

use sysdeck_color::{Display, parse_edid};
use sysdeck_compositor::backend::drm::hdr::HdrCapabilities;
use sysdeck_compositor::reexports::drm::control::{Device, connector};

/// The most properties of a connector looked at: what the kernel says is not trusted either.
const MOST_PROPERTIES: usize = 128;

/// What the EDID of a monitor gives: how it looks, and what it says of HDR.
pub struct Edid {
    pub display: Option<Display>,
    /// The monitor says that it takes some HDR; whether its connector can send it is tested when it is tried.
    pub hdr: Option<HdrCapabilities>,
}

/// The EDID of the monitor, if it has one and it is well made.
pub fn edid_of(card: &impl Device, info: &connector::Info) -> Edid {
    let bytes = blob_of(card, info);
    Edid {
        display: bytes.as_deref().and_then(|bytes| parse_edid(bytes).ok()),
        hdr: bytes.as_deref().and_then(HdrCapabilities::from_edid),
    }
}

fn blob_of(card: &impl Device, info: &connector::Info) -> Option<Vec<u8>> {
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
    card.get_property_blob(blob).ok()
}
