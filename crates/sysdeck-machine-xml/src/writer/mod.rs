//! The writer: libvirt domain XML from an `Applicable` profile, and from nothing else.
//!
//! The parameter type is the gate: a profile with host devices is a `Draft`, which has no way
//! to reach this function. The output goes through `verify` before it is returned.
//!
//! Not in the XML, by design: `connection` (it picks the libvirt connection), `autostart` (a
//! flag libvirt keeps outside the domain) and the `sha256` of an image (checked before the
//! attach, not libvirt's business). The `template` is written as the clock offset and in the one
//! `<metadata>` element of sysdeck (`crate::metadata`), which is how it is read back.

mod devices;
mod hardware;
mod metadata;
mod out;

use crate::error::XmlError;
use crate::verify::verify;
use out::Out;
use sysdeck_machine_spec::{Applicable, HostPath};

/// The domain XML of a profile. `home` expands the `~/` of paths.
pub fn to_xml(profile: &Applicable, home: &HostPath) -> Result<String, XmlError> {
    let p = profile.profile();
    let mut out = Out::new();
    out.open("domain", &[("type", "kvm")])?;
    out.text("name", &[], p.name.as_str())?;
    if let Some(uuid) = &p.uuid {
        out.text("uuid", &[], &uuid.to_string())?;
    }
    if !p.description.as_str().is_empty() {
        out.text("description", &[], p.description.as_str())?;
    }
    metadata::write(&mut out, p)?;
    hardware::write(&mut out, p)?;
    devices::write(&mut out, p, home)?;
    out.close("domain")?;
    let xml = out.finish()?;
    verify(&xml)?;
    Ok(xml)
}
