//! USB printers from sysfs and the database of udev: an interface of class 7 (printer) and, when
//! the `usblp` driver is bound, its `ieee1284_id`. No device is opened and no program is run.
//! Everything is best effort: a file that is missing or unreadable is a field left empty, and
//! only a device without ids is dropped. What is read is bounded (names, sizes, counts).

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use sysdeck_ipp::SafeText;

use super::model::{MOST_USB, TEXT_WIDTH, UsbPrinter};

/// The class of a printer in `bInterfaceClass`.
const PRINTER_CLASS: u8 = 7;
/// The most entries of the directory that are looked at.
const MOST_ENTRIES: usize = 4096;
/// The most bytes of one attribute that are read; the device id is the longest.
const ATTRIBUTE_BYTES: u64 = 2048;
/// The most bytes of one udev database file that are read.
const UDEV_BYTES: u64 = 64 * 1024;
/// A name of sysfs is `1-4.2` or `1-4.2:1.0`: this long at most.
const NAME_BYTES: usize = 64;
/// The major number of the device files of USB, `/dev/bus/usb`.
const USB_MAJOR: u32 = 189;

/// Where the two trees are; the tests put them in a temporary folder.
#[derive(Debug, Clone)]
pub struct Roots {
    pub sys: PathBuf,
    pub udev: PathBuf,
}

impl Roots {
    pub fn system() -> Self {
        Self {
            sys: "/sys".into(),
            udev: "/run/udev".into(),
        }
    }
}

/// The printers on the USB buses, in the order of their names in sysfs.
pub fn scan(roots: &Roots) -> Vec<UsbPrinter> {
    let devices = roots.sys.join("bus/usb/devices");
    let Ok(listing) = fs::read_dir(&devices) else {
        return vec![];
    };
    let mut names: Vec<String> = listing
        .take(MOST_ENTRIES)
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| valid_name(name))
        .collect();
    names.sort();
    // One entry for each device, whatever number of printer interfaces it has.
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for name in &names {
        let Some((device, _)) = name.split_once(':') else {
            continue;
        };
        let interface = devices.join(name);
        if class_of(&interface) != Some(PRINTER_CLASS) {
            continue;
        }
        let id = attribute(&interface.join("ieee1284_id"));
        let known = found.entry(device.to_owned()).or_default();
        if known.is_none() {
            *known = id;
        }
    }
    found
        .into_iter()
        .filter_map(|(device, id)| printer(roots, &device, id))
        .take(MOST_USB)
        .collect()
}

/// Only the characters of a name of sysfs, so that it is a single path component.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_BYTES
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b':'))
}

fn class_of(interface: &Path) -> Option<u8> {
    u8::from_str_radix(&attribute(&interface.join("bInterfaceClass"))?, 16).ok()
}

fn printer(roots: &Roots, device: &str, id: Option<String>) -> Option<UsbPrinter> {
    let base = roots.sys.join("bus/usb/devices").join(device);
    let hex = |file: &str| u16::from_str_radix(&attribute(&base.join(file))?, 16).ok();
    let number = |file: &str| attribute(&base.join(file))?.parse::<u32>().ok();
    let (vendor_id, product_id) = (hex("idVendor")?, hex("idProduct")?);
    let position = number("busnum").zip(number("devnum"));
    let udev = position.map(|(bus, dev)| database(&roots.udev, bus, dev));
    let from_database = |key: &str| udev.as_ref().and_then(|keys| keys.get(key).cloned());
    let text = |value: Option<String>| {
        value
            .map(|value| SafeText::new(&value, TEXT_WIDTH))
            .filter(|value| !value.is_empty())
    };
    Some(UsbPrinter {
        vendor_id,
        product_id,
        manufacturer: text(
            attribute(&base.join("manufacturer"))
                .or_else(|| from_database("ID_VENDOR_FROM_DATABASE")),
        ),
        product: text(
            attribute(&base.join("product")).or_else(|| from_database("ID_MODEL_FROM_DATABASE")),
        ),
        serial: text(attribute(&base.join("serial")).or_else(|| from_database("ID_SERIAL_SHORT"))),
        device_id: text(id),
        bus_path: position.and_then(bus_path),
        sysfs: device.to_owned(),
    })
}

/// `/dev/bus/usb/001/004`, for a bus and a device number that fit three digits.
fn bus_path((bus, device): (u32, u32)) -> Option<String> {
    (bus <= 999 && device <= 999).then(|| format!("/dev/bus/usb/{bus:03}/{device:03}"))
}

/// A file of sysfs as text: at most [`ATTRIBUTE_BYTES`] of it, trimmed, empty is nothing.
fn attribute(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(ATTRIBUTE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// The `E:KEY=VALUE` lines of the udev database for the device file of this bus and device.
/// The minor of a device file of USB is `(bus - 1) * 128 + (device - 1)`.
fn database(udev: &Path, bus: u32, device: u32) -> BTreeMap<String, String> {
    let minor = bus.saturating_sub(1) * 128 + device.saturating_sub(1);
    let path = udev.join("data").join(format!("c{USB_MAJOR}:{minor}"));
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(UDEV_BYTES).read_to_end(&mut bytes));
    if read.is_err() {
        return BTreeMap::new();
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| line.strip_prefix("E:")?.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.trim().to_owned()))
        .collect()
}

#[cfg(test)]
mod tests;
