//! The reader: a domain XML from libvirt, which is untrusted, into what the schema can say.
//!
//! The document is parsed with the bounds of `limits`, scanned for what locks a machine, and
//! then consumed piece by piece into a profile. Whatever stays unconsumed is listed by path,
//! so an export can say what it did not carry. The profile is not checked here: give it to
//! `sysdeck_machine_spec::check` like any other.

mod devices;
mod hardware;
mod lock;
mod report;
mod storage;
mod sysdeck;
mod units;

pub use lock::LockReason;

use crate::error::XmlError;
use crate::tree::{Node, parse};
use sysdeck_machine_spec::{
    Description, HostDevice, MachineName, MachineUuid, Profile, SchemaVersion,
};

/// What a domain XML says in the terms of the schema, with what was left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadDomain {
    pub profile: Profile<HostDevice>,
    /// Every element or attribute that is not in the profile, by path (`/domain/devices/video`).
    pub unmapped: Vec<String>,
    /// Why the machine is locked; empty when it may be exported.
    pub locked: Vec<LockReason>,
}

impl ReadDomain {
    /// Locked machines can be looked at, started and stopped, and nothing else.
    pub fn exportable(&self) -> bool {
        self.locked.is_empty()
    }

    /// The elements an export would lose: nothing is silently dropped.
    pub fn unmapped_count(&self) -> usize {
        self.unmapped.len()
    }
}

/// Reads the XML of a domain. Errors are for what cannot be read at all (not XML, over a bound,
/// no name or memory); a domain that is merely odd is `Ok`, locked or with unmapped parts.
pub fn read_domain(xml: &[u8]) -> Result<ReadDomain, XmlError> {
    let mut root = parse(xml)?;
    if root.name != "domain" {
        return Err(XmlError::NotADomain);
    }
    let locked = lock::scan(&root);
    let profile = build(&mut root)?;
    Ok(ReadDomain {
        profile,
        unmapped: report::unmapped(&root),
        locked,
    })
}

fn leaf(domain: &mut Node, name: &str) -> Option<String> {
    domain.take_child(name).map(|n| n.content().to_owned())
}

fn build(domain: &mut Node) -> Result<Profile<HostDevice>, XmlError> {
    domain.taken = true;
    domain.take_attr("type");
    domain.take_attr("id");
    let name = leaf(domain, "name").ok_or(XmlError::Missing("name"))?;
    let uuid = leaf(domain, "uuid")
        .map(|text| MachineUuid::parse(&text))
        .transpose()?;
    let description = leaf(domain, "description").unwrap_or_default();
    let template = sysdeck::take_template(domain);
    let hw = hardware::map(domain)?;
    let dev = devices::map(domain)?;
    Ok(Profile {
        schema: SchemaVersion,
        name: MachineName::new(&name)?,
        description: Description::new(&description)?,
        uuid,
        connection: sysdeck_machine_spec::Connection::default(),
        machine: hw.machine,
        template,
        boot: hw.boot,
        autostart: false,
        video: dev.video,
        sound: dev.sound,
        usb_redirect: dev.usb_redirect,
        firmware: sysdeck_machine_spec::Firmware {
            kind: hw.firmware,
            secure_boot: hw.secure_boot,
            tpm: dev.tpm,
        },
        cpu: hw.cpu,
        memory: sysdeck_machine_spec::Memory {
            size: hw.memory,
            balloon: dev.balloon,
        },
        graphics: dev.graphics,
        channels: dev.channels,
        disks: dev.disks,
        networks: dev.networks,
        shared_folders: dev.shared_folders,
        host_devices: Vec::new(),
    })
}
