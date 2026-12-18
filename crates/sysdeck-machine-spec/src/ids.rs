//! Identifiers made of hexadecimal: MAC, uuid, PCI address, USB id and SHA-256.

use crate::error::SpecError;
use serde::Deserialize;
use std::fmt;

fn hex(text: &str, field: &'static str) -> Result<u64, SpecError> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SpecError::invalid(field, "not hexadecimal"));
    }
    u64::from_str_radix(text, 16).map_err(|_| SpecError::invalid(field, "not hexadecimal"))
}

fn small(text: &str, field: &'static str, max: u64) -> Result<u64, SpecError> {
    let value = hex(text, field)?;
    if value > max {
        return Err(SpecError::invalid(field, "out of range"));
    }
    Ok(value)
}

/// A unicast hardware address, `52:54:00:12:34:56`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct Mac([u8; 6]);

impl Mac {
    pub fn parse(text: &str) -> Result<Self, SpecError> {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() != 6 || parts.iter().any(|p| p.len() != 2) {
            return Err(SpecError::invalid("mac", "six pairs of hexadecimal digits"));
        }
        let mut bytes = [0u8; 6];
        for (slot, part) in bytes.iter_mut().zip(&parts) {
            *slot = u8::try_from(small(part, "mac", 0xff)?)
                .map_err(|_| SpecError::invalid("mac", "out of range"))?;
        }
        if bytes[0] & 1 == 1 {
            return Err(SpecError::invalid(
                "mac",
                "multicast and broadcast addresses are refused",
            ));
        }
        if bytes == [0; 6] {
            return Err(SpecError::invalid("mac", "the zero address is refused"));
        }
        Ok(Self(bytes))
    }
}

impl TryFrom<String> for Mac {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::parse(&text)
    }
}

impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = self.0;
        write!(
            f,
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5]
        )
    }
}

/// What the profile says of a card's address: `"auto"` or a fixed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(try_from = "String")]
pub enum MacSetting {
    #[default]
    Auto,
    Fixed(Mac),
}

impl TryFrom<String> for MacSetting {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        if text == "auto" {
            Ok(Self::Auto)
        } else {
            Mac::parse(&text).map(Self::Fixed)
        }
    }
}

/// A machine's uuid, `8-4-4-4-12` hexadecimal, never all zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct MachineUuid(u128);

impl MachineUuid {
    pub fn parse(text: &str) -> Result<Self, SpecError> {
        let bad = || SpecError::invalid("uuid", "write it as 8-4-4-4-12 hexadecimal digits");
        let groups: Vec<&str> = text.split('-').collect();
        let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        if lengths != [8, 4, 4, 4, 12] {
            return Err(bad());
        }
        let digits = groups.concat();
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let value = u128::from_str_radix(&digits, 16).map_err(|_| bad())?;
        if value == 0 {
            return Err(SpecError::invalid("uuid", "the nil uuid is refused"));
        }
        Ok(Self(value))
    }
}

impl TryFrom<String> for MachineUuid {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::parse(&text)
    }
}

impl fmt::Display for MachineUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            v >> 96,
            (v >> 80) & 0xffff,
            (v >> 64) & 0xffff,
            (v >> 48) & 0xffff,
            v & 0xffff_ffff_ffff
        )
    }
}

/// A PCI address `dddd:bb:ss.f`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct PciAddress {
    domain: u16,
    bus: u8,
    slot: u8,
    function: u8,
}

impl PciAddress {
    pub fn parse(text: &str) -> Result<Self, SpecError> {
        let bad = || SpecError::invalid("pci", "write it as 0000:03:00.0");
        let parts: Vec<&str> = text.split([':', '.']).collect();
        let [domain, bus, slot, function] = parts.as_slice() else {
            return Err(bad());
        };
        let narrow = |v: u64| u8::try_from(v).map_err(|_| bad());
        let address = Self {
            domain: u16::try_from(small(domain, "pci", 0xffff)?).map_err(|_| bad())?,
            bus: narrow(small(bus, "pci", 0xff)?)?,
            slot: narrow(small(slot, "pci", 0x1f)?)?,
            function: narrow(small(function, "pci", 7)?)?,
        };
        // The separators and the widths are the canonical form or nothing.
        if address.to_string().eq_ignore_ascii_case(text) {
            Ok(address)
        } else {
            Err(bad())
        }
    }
}

impl TryFrom<String> for PciAddress {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::parse(&text)
    }
}

impl fmt::Display for PciAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04x}:{:02x}:{:02x}.{:x}",
            self.domain, self.bus, self.slot, self.function
        )
    }
}

/// A USB `vendor:product` pair, `046d:c52b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct UsbId {
    vendor: u16,
    product: u16,
}

impl UsbId {
    pub fn parse(text: &str) -> Result<Self, SpecError> {
        let bad = || SpecError::invalid("usb", "write it as 046d:c52b");
        let (vendor, product) = text.split_once(':').ok_or_else(bad)?;
        if vendor.len() != 4 || product.len() != 4 {
            return Err(bad());
        }
        let narrow = |v: u64| u16::try_from(v).map_err(|_| bad());
        Ok(Self {
            vendor: narrow(small(vendor, "usb", 0xffff)?)?,
            product: narrow(small(product, "usb", 0xffff)?)?,
        })
    }
}

impl TryFrom<String> for UsbId {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::parse(&text)
    }
}

impl fmt::Display for UsbId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}:{:04x}", self.vendor, self.product)
    }
}

/// A SHA-256 as 64 hexadecimal digits, kept in lower case.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct Sha256Hex(String);

impl Sha256Hex {
    pub fn parse(text: &str) -> Result<Self, SpecError> {
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(SpecError::invalid("sha256", "64 hexadecimal digits"));
        }
        Ok(Self(text.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256Hex {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::parse(&text)
    }
}

#[cfg(test)]
#[path = "ids_tests.rs"]
mod tests;
