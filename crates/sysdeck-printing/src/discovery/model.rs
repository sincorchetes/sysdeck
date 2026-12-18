//! What discovery finds, as data. Everything here came from a device, from the network or from
//! `/sys`, so it is untrusted: text is a `SafeText` (controls and format characters removed, cut),
//! a host or a resource is kept only if it passes the rules of `docs/design/printing.md`
//! ("Connection selector"), and the counts are bounded.

use std::net::IpAddr;

use sysdeck_ipp::SafeText;

/// USB printers kept from one scan.
pub const MOST_USB: usize = 32;
/// Network printers kept from one search, over all the service types.
pub const MOST_NETWORK: usize = 64;
/// Width at which a name, a model or an id is cut.
pub const TEXT_WIDTH: usize = 120;

/// A printer on a USB port: what sysfs and udev say, with no device opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbPrinter {
    pub vendor_id: u16,
    pub product_id: u16,
    pub manufacturer: Option<SafeText>,
    pub product: Option<SafeText>,
    /// Only if the device gives one.
    pub serial: Option<SafeText>,
    /// The IEEE 1284 device id, when the `usblp` driver is bound and says it.
    pub device_id: Option<SafeText>,
    /// The device file, `/dev/bus/usb/BBB/DDD`.
    pub bus_path: Option<String>,
    /// The name of the device in sysfs, such as `1-4.2`.
    pub sysfs: String,
}

impl UsbPrinter {
    /// The value of a key of the device id, such as `MFG` or `MDL` (`CMD` is another).
    pub fn device_id_field(&self, key: &str) -> Option<SafeText> {
        let id = self.device_id.as_ref()?.as_str();
        id.split(';')
            .filter_map(|part| part.split_once(':'))
            .find(|(name, _)| name.trim().eq_ignore_ascii_case(key))
            .map(|(_, value)| SafeText::new(value.trim(), TEXT_WIDTH))
            .filter(|value| !value.is_empty())
    }

    /// The make and the model as the device id says them, else as the descriptors do.
    pub fn make_and_model(&self) -> (Option<SafeText>, Option<SafeText>) {
        let make = self
            .device_id_field("MFG")
            .or_else(|| self.manufacturer.clone());
        let model = self.device_id_field("MDL").or_else(|| self.product.clone());
        (make, model)
    }
}

/// The DNS-SD service types of printers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServiceKind {
    Ipp,
    Ipps,
    /// LPD: listed, but the panel offers it only as not supported.
    Lpd,
}

impl ServiceKind {
    pub const ALL: [Self; 3] = [Self::Ipps, Self::Ipp, Self::Lpd];

    /// The type to browse for.
    pub fn service_type(self) -> &'static str {
        match self {
            Self::Ipp => "_ipp._tcp",
            Self::Ipps => "_ipps._tcp",
            Self::Lpd => "_printer._tcp",
        }
    }
}

/// A printer announced on the network (mDNS and DNS-SD, through avahi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkPrinter {
    /// The name of the service, as announced.
    pub service: SafeText,
    pub kind: ServiceKind,
    /// A DNS name that passed the check of `host`, without the final dot.
    pub host: Option<String>,
    pub address: Option<IpAddr>,
    pub port: u16,
    /// `rp` of the TXT record, without the first slash, if it is a valid resource.
    pub resource: Option<String>,
    /// `ty`: make and model.
    pub model: SafeText,
    pub note: SafeText,
    /// `UUID`, if it has the form of one.
    pub uuid: Option<String>,
    /// `pdl`: the formats it takes.
    pub formats: SafeText,
    pub color: Option<bool>,
    pub duplex: Option<bool>,
    /// IPP or IPPS and it says what it prints (`URF` or `pdl`): driverless can be tried first.
    pub driverless: bool,
}

/// What one look found. `network` is `None` when avahi is not there to ask.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub usb: Vec<UsbPrinter>,
    pub network: Option<Vec<NetworkPrinter>>,
}

#[cfg(test)]
mod tests;
