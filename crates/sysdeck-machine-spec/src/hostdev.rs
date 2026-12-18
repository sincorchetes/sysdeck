//! Host devices (PCI and USB passthrough): typed in the schema, never applicable yet.
//!
//! What the type system guarantees: `Profile<HostDevice>` can hold a host device and is only a
//! `Draft`; `Profile<Never>` (inside `Applicable`) holds `Vec<Never>`, and `Never` has no values,
//! so that vector is empty by construction and no `<hostdev>` can reach a writer through it.

use crate::error::SpecError;
use crate::ids::{PciAddress, UsbId};
use crate::limits::MAX_ALSO;
use serde::Deserialize;

/// Flipped, together with the type below, in the PR of the IOMMU and polkit milestone (step 12).
pub const HOST_DEVICES_ENABLED: bool = false;

/// The host device type of an `Applicable` profile.
pub type AppliedHostDevice = Never;

/// A type with no values: a `Vec<Never>` can only be empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Never {}

/// Says whether a host-device type can hold a device. A test ties it to `HOST_DEVICES_ENABLED`.
pub trait HoldsDevices {
    const HOLDS_DEVICES: bool;
}

impl HoldsDevices for Never {
    const HOLDS_DEVICES: bool = false;
}

impl HoldsDevices for HostDevice {
    const HOLDS_DEVICES: bool = true;
}

/// One host device of a profile: a PCI function (with the other functions of its IOMMU group) or a USB device.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostDevice {
    pub pci: Option<PciAddress>,
    #[serde(default)]
    pub also: Vec<PciAddress>,
    pub usb: Option<UsbId>,
}

/// What a host device is, once it is known to be one or the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostDeviceKind {
    Pci,
    Usb,
}

impl HostDevice {
    /// Exactly one of `pci` and `usb`; `also` only beside `pci`, within its bound.
    pub fn kind(&self) -> Result<HostDeviceKind, SpecError> {
        if self.also.len() > MAX_ALSO {
            return Err(SpecError::TooMany {
                what: "also entries",
                max: MAX_ALSO,
            });
        }
        match (self.pci, self.usb) {
            (Some(_), None) => Ok(HostDeviceKind::Pci),
            (None, Some(_)) if self.also.is_empty() => Ok(HostDeviceKind::Usb),
            (None, Some(_)) => Err(SpecError::Conflict("`also` goes with `pci`, not `usb`")),
            _ => Err(SpecError::Conflict(
                "a host device is one of `pci` or `usb`",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pci(text: &str) -> PciAddress {
        PciAddress::parse(text).unwrap()
    }

    #[test]
    fn the_switch_and_the_applied_type_agree() {
        assert_eq!(
            HOST_DEVICES_ENABLED,
            <AppliedHostDevice as HoldsDevices>::HOLDS_DEVICES
        );
        const { assert!(<HostDevice as HoldsDevices>::HOLDS_DEVICES) };
    }

    #[test]
    fn a_vector_of_never_is_empty_and_its_values_cannot_be_named() {
        // `Never` has no variants: there is no expression of this type, so this vector is the
        // only vector there can be.
        let none: Vec<Never> = Vec::new();
        assert!(none.is_empty());
        assert_eq!(std::mem::size_of::<Never>(), 0);
    }

    #[test]
    fn a_device_is_pci_or_usb_never_both_or_neither() {
        let usb = UsbId::parse("046d:c52b").unwrap();
        let device = |pci_addr, also: Vec<PciAddress>, usb_id| HostDevice {
            pci: pci_addr,
            also,
            usb: usb_id,
        };
        assert_eq!(
            device(Some(pci("0000:03:00.0")), vec![pci("0000:03:00.1")], None).kind(),
            Ok(HostDeviceKind::Pci)
        );
        assert_eq!(
            device(None, vec![], Some(usb)).kind(),
            Ok(HostDeviceKind::Usb)
        );
        assert!(device(None, vec![], None).kind().is_err());
        assert!(
            device(Some(pci("0000:03:00.0")), vec![], Some(usb))
                .kind()
                .is_err()
        );
        assert!(
            device(None, vec![pci("0000:03:00.1")], Some(usb))
                .kind()
                .is_err()
        );
    }

    #[test]
    fn each_refusal_says_its_own_reason() {
        let usb = UsbId::parse("046d:c52b").unwrap();
        let also_with_usb = HostDevice {
            pci: None,
            also: vec![pci("0000:03:00.0")],
            usb: Some(usb),
        };
        assert_eq!(
            also_with_usb.kind(),
            Err(SpecError::Conflict("`also` goes with `pci`, not `usb`"))
        );
        let both = HostDevice {
            pci: Some(pci("0000:03:00.0")),
            also: vec![],
            usb: Some(usb),
        };
        assert_eq!(
            both.kind(),
            Err(SpecError::Conflict(
                "a host device is one of `pci` or `usb`"
            ))
        );
    }

    #[test]
    fn also_is_bounded() {
        let many = |n| HostDevice {
            pci: Some(pci("0000:03:00.0")),
            also: vec![pci("0000:03:00.1"); n],
            usb: None,
        };
        assert!(many(MAX_ALSO).kind().is_ok());
        assert!(many(MAX_ALSO + 1).kind().is_err());
    }
}
