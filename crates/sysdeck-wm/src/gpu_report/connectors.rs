//! Asks the card, through its node, what each monitor that is plugged in says of color: its EDID,
//! and the properties that the driver gives to its connector and its CRTC. It only reads: no
//! mode is set and nothing is changed, so it can be done while the compositor has the screen.

use std::error::Error;
use std::fs::OpenOptions;
use std::os::fd::OwnedFd;
use std::path::Path;

use sysdeck_color::parse_edid;
use sysdeck_compositor::backend::drm::DrmDeviceFd;
use sysdeck_compositor::reexports::drm::control::{Device, ResourceHandle, connector, property};
use sysdeck_compositor::utils::DeviceFd;

use super::screens::Screen;

/// The most monitors and properties read: what the kernel says is not trusted either.
const MOST_CONNECTORS: usize = 32;
const MOST_PROPERTIES: usize = 128;

/// One property of an object of the card, as it was read.
struct Property {
    name: String,
    value: u64,
    kind: property::ValueType,
}

fn properties(card: &DrmDeviceFd, handle: impl ResourceHandle) -> Vec<Property> {
    let Ok(set) = card.get_properties(handle) else {
        return Vec::new();
    };
    let (ids, values) = set.as_props_and_values();
    ids.iter()
        .zip(values)
        .take(MOST_PROPERTIES)
        .filter_map(|(id, value)| {
            let info = card.get_property(*id).ok()?;
            Some(Property {
                name: info.name().to_str().ok()?.to_owned(),
                value: *value,
                kind: info.value_type(),
            })
        })
        .collect()
}

/// The names of what an enumeration offers.
fn names(kind: &property::ValueType) -> Option<Vec<String>> {
    let property::ValueType::Enum(values) = kind else {
        return None;
    };
    let (_, entries) = values.values();
    Some(
        entries
            .iter()
            .filter_map(|entry| entry.name().to_str().ok().map(str::to_owned))
            .collect(),
    )
}

fn open(card: &Path) -> Result<DrmDeviceFd, Box<dyn Error>> {
    // Reading needs no more than a way in; the one with writing is tried first.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(card)
        .or_else(|_| OpenOptions::new().read(true).open(card))?;
    Ok(DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file))))
}

/// What the table of the CRTC says of itself.
fn crtc_of(card: &DrmDeviceFd, info: &connector::Info, screen: &mut Screen) {
    let crtc = info
        .current_encoder()
        .and_then(|encoder| card.get_encoder(encoder).ok())
        .and_then(|encoder| encoder.crtc());
    let Some(crtc) = crtc else {
        return;
    };
    for property in properties(card, crtc) {
        match property.name.as_str() {
            "GAMMA_LUT_SIZE" => screen.gamma_lut = Some(property.value),
            "DEGAMMA_LUT" => screen.degamma_lut = true,
            "CTM" => screen.ctm = true,
            _ => {}
        }
    }
}

/// The monitors plugged into a card, with what they and the driver say of color.
pub fn read(path: &Path) -> Result<Vec<Screen>, Box<dyn Error>> {
    let card = open(path)?;
    let label = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("card")
        .to_owned();
    let mut screens = Vec::new();
    for handle in card
        .resource_handles()?
        .connectors()
        .iter()
        .take(MOST_CONNECTORS)
    {
        let Ok(info) = card.get_connector(*handle, false) else {
            continue;
        };
        if info.state() != connector::State::Connected {
            continue;
        }
        let mut screen = Screen {
            name: format!("{}-{}", info.interface().as_str(), info.interface_id()),
            card: label.clone(),
            ..Screen::default()
        };
        for property in properties(&card, *handle) {
            match property.name.as_str() {
                "EDID" => {
                    screen.display = card
                        .get_property_blob(property.value)
                        .ok()
                        .and_then(|bytes| parse_edid(&bytes).ok());
                }
                "Colorspace" => screen.colorspaces = names(&property.kind),
                "HDR_OUTPUT_METADATA" => screen.hdr_metadata = true,
                "max bpc" => {
                    if let property::ValueType::UnsignedRange(least, most) = property.kind {
                        screen.max_bpc = Some((least, most));
                    }
                }
                "vrr_capable" => screen.vrr_capable = Some(property.value != 0),
                _ => {}
            }
        }
        crtc_of(&card, &info, &mut screen);
        screens.push(screen);
    }
    Ok(screens)
}
