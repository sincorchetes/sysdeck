//! What libvirt-dbus calls things: its names, the flags of its methods and the shape of a domain path.

use sysdeck_libvirt::HvError;
use zbus::OwnedObjectPath;

pub(crate) const SERVICE: &str = "org.libvirt";
pub(crate) const CONNECT_PATH: &str = "/org/libvirt/QEMU";
pub(crate) const CONNECT: &str = "org.libvirt.Connect";
pub(crate) const DOMAIN: &str = "org.libvirt.Domain";
const DOMAIN_PREFIX: &str = "/org/libvirt/QEMU/domain/";
pub(crate) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// `ListDomains` flags: none lists every domain, 1 only the active ones.
pub(crate) const LIST_ALL: u32 = 0;
pub(crate) const LIST_ACTIVE: u32 = 1;
/// `VIR_DOMAIN_XML_INACTIVE`. The `SECURE` flag (1) is never sent: it puts a password in the text.
pub(crate) const XML_INACTIVE: u32 = 2;
pub(crate) const XML_LIVE: u32 = 0;
/// The groups of `GetStats` (`VIR_DOMAIN_STATS_*`: cpu 2, balloon 4, vcpu 8, interface 16,
/// block 32): vCPUs and balloon for the size, and the four of the counters.
pub(crate) const STATS_SIZE: u32 = 12;
pub(crate) const STATS_COUNTERS: u32 = 54;

/// The object path of a domain, and nothing else: a path outside the domains of libvirt-dbus is
/// a reply that is wrong, and is never asked anything.
pub(crate) fn domain_path(path: &OwnedObjectPath) -> Result<String, HvError> {
    let path = path.as_str();
    // An object path cannot end in `/`, so what starts with the prefix has a name after it.
    if path.starts_with(DOMAIN_PREFIX) {
        Ok(path.to_owned())
    } else {
        Err(HvError::Malformed("an object that is not a domain"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(text).unwrap()
    }

    #[test]
    fn only_a_domain_of_libvirt_dbus_is_asked_anything() {
        assert!(domain_path(&path("/org/libvirt/QEMU/domain/_5d1c")).is_ok());
        for bad in [
            "/org/libvirt/QEMU",
            "/org/libvirt/QEMU/network/_x",
            "/org/libvirt/QEMU/domains/_x",
            "/",
            "/org/freedesktop/DBus",
        ] {
            assert!(domain_path(&path(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_flags_never_ask_for_a_secret() {
        assert_eq!(XML_INACTIVE & 1, 0, "VIR_DOMAIN_XML_SECURE is bit 0");
        assert_eq!(XML_LIVE & 1, 0);
        assert_eq!((LIST_ALL, LIST_ACTIVE), (0, 1));
    }
}
