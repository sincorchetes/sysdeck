//! What locks a machine: free XML and the other elements that the closed schema refuses
//! (`docs/design/machines.md`, "Source of truth"). The scan runs on the whole document before
//! anything is consumed, so a locking element cannot hide inside what the mapper skips.

use crate::metadata::{Found, find};
use crate::tree::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockReason {
    /// The `qemu` namespace: `<qemu:commandline>` and its relatives.
    QemuNamespace,
    /// Any `<hostdev>`: the schema holds host devices only as a `Draft`, never applied.
    Hostdev,
    /// A disk of type `block` or a `/dev/` path.
    BlockDisk,
    /// `<seclabel type='none'>` or `relabel='no'`: sVirt confinement off.
    SeclabelNone,
    LaunchSecurity,
    /// `<memoryBacking><locked/>`: pinned host RAM.
    LockedMemory,
    /// A `<script>`: a host program run when the card comes up.
    Script,
    EthernetCard,
    /// A serial or console on a file, a device, a pipe or a TCP socket of the host.
    HostCharDevice,
    /// Graphics that listen on something wider than the loopback or a unix socket.
    ExposedGraphics,
    /// Something that names the namespace of sysdeck but is not exactly its one element:
    /// duplicated, in another place, with another URI or prefix, or with more in it.
    SysdeckMetadata,
}

impl LockReason {
    /// The key of the translated text.
    pub const fn code(self) -> &'static str {
        match self {
            Self::QemuNamespace => "machines.lock.qemu_namespace",
            Self::Hostdev => "machines.lock.hostdev",
            Self::BlockDisk => "machines.lock.block_disk",
            Self::SeclabelNone => "machines.lock.seclabel_none",
            Self::LaunchSecurity => "machines.lock.launch_security",
            Self::LockedMemory => "machines.lock.locked_memory",
            Self::Script => "machines.lock.script",
            Self::EthernetCard => "machines.lock.ethernet_card",
            Self::HostCharDevice => "machines.lock.host_char_device",
            Self::ExposedGraphics => "machines.lock.exposed_graphics",
            Self::SysdeckMetadata => "machines.lock.sysdeck_metadata",
        }
    }
}

const QEMU_NAMESPACE: &str = "libvirt.org/schemas/domain/qemu";
const LOOPBACK: [&str; 3] = ["127.0.0.1", "::1", "localhost"];

/// Every reason found, once each, in document order.
pub fn scan(root: &Node) -> Vec<LockReason> {
    let mut found = Vec::new();
    visit(root, &mut found);
    if find(root) == Found::Invalid {
        found.push(LockReason::SysdeckMetadata);
    }
    found
}

fn visit(node: &Node, found: &mut Vec<LockReason>) {
    if let Some(reason) = reason_of(node)
        && !found.contains(&reason)
    {
        found.push(reason);
    }
    for child in &node.children {
        visit(child, found);
    }
}

fn reason_of(node: &Node) -> Option<LockReason> {
    let kind = node.attr("type");
    let qemu_attr = node
        .attrs
        .iter()
        .any(|(key, value)| key.starts_with("xmlns:qemu") || value.contains(QEMU_NAMESPACE));
    match node.name.as_str() {
        name if name.starts_with("qemu:") || qemu_attr => Some(LockReason::QemuNamespace),
        "hostdev" => Some(LockReason::Hostdev),
        "disk" if kind == Some("block") => Some(LockReason::BlockDisk),
        "source" if is_dev_path(node) => Some(LockReason::BlockDisk),
        "seclabel" if kind == Some("none") || node.attr("relabel") == Some("no") => {
            Some(LockReason::SeclabelNone)
        }
        "launchSecurity" => Some(LockReason::LaunchSecurity),
        "memoryBacking" if node.children.iter().any(|c| c.name == "locked") => {
            Some(LockReason::LockedMemory)
        }
        "script" => Some(LockReason::Script),
        "interface" if kind == Some("ethernet") => Some(LockReason::EthernetCard),
        "serial" | "console" if matches!(kind, Some("file" | "dev" | "pipe" | "tcp")) => {
            Some(LockReason::HostCharDevice)
        }
        "graphics" if is_exposed(node) => Some(LockReason::ExposedGraphics),
        _ => None,
    }
}

fn is_dev_path(node: &Node) -> bool {
    ["dev", "file", "path"]
        .iter()
        .filter_map(|key| node.attr(key))
        .any(|path| path.starts_with("/dev/"))
}

fn is_exposed(graphics: &Node) -> bool {
    let wide = |address: &str| !LOOPBACK.contains(&address);
    graphics.attr("listen").is_some_and(wide)
        || graphics.children.iter().any(|listen| {
            listen.name == "listen"
                && (listen.attr("type") == Some("network")
                    || listen.attr("address").is_some_and(wide))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::parse;

    fn locks(xml: &str) -> Vec<LockReason> {
        scan(&parse(xml.as_bytes()).expect("test xml"))
    }

    #[test]
    fn each_rule_has_its_reason() {
        use LockReason::*;
        let cases = [
            ("<d><qemu:commandline/></d>", QemuNamespace),
            (
                "<d xmlns:qemu='http://libvirt.org/schemas/domain/qemu/1.0'/>",
                QemuNamespace,
            ),
            ("<d><hostdev mode='subsystem'/></d>", Hostdev),
            ("<d><disk type='block'/></d>", BlockDisk),
            (
                "<d><disk type='file'><source file='/dev/sda'/></disk></d>",
                BlockDisk,
            ),
            ("<d><seclabel type='none'/></d>", SeclabelNone),
            (
                "<d><seclabel type='dynamic' relabel='no'/></d>",
                SeclabelNone,
            ),
            ("<d><launchSecurity type='sev'/></d>", LaunchSecurity),
            (
                "<d><memoryBacking><locked/></memoryBacking></d>",
                LockedMemory,
            ),
            (
                "<d><interface type='bridge'><script path='/x'/></interface></d>",
                Script,
            ),
            ("<d><interface type='ethernet'/></d>", EthernetCard),
            ("<d><serial type='file'/></d>", HostCharDevice),
            ("<d><console type='tcp'/></d>", HostCharDevice),
            (
                "<d><graphics type='vnc' listen='0.0.0.0'/></d>",
                ExposedGraphics,
            ),
            (
                "<d><graphics><listen type='address' address='10.0.0.1'/></graphics></d>",
                ExposedGraphics,
            ),
            (
                "<d><graphics><listen type='network' network='x'/></graphics></d>",
                ExposedGraphics,
            ),
        ];
        for (xml, reason) in cases {
            assert_eq!(locks(xml), vec![reason], "{xml}");
        }
    }

    #[test]
    fn harmless_look_alikes_do_not_lock() {
        for xml in [
            "<d><disk type='file'><source file='/srv/a.iso'/></disk></d>",
            "<d><seclabel type='dynamic' model='apparmor'/></d>",
            "<d><memoryBacking><source type='memfd'/></memoryBacking></d>",
            "<d><serial type='pty'/><console type='pty'/></d>",
            "<d><graphics type='vnc' listen='127.0.0.1'/></d>",
            "<d><graphics><listen type='address' address='::1'/><listen type='socket'/></graphics></d>",
            "<d><interface type='network'/><metadata><x:a xmlns:x='urn:x'/></metadata></d>",
        ] {
            assert_eq!(locks(xml), vec![], "{xml}");
        }
    }

    #[test]
    fn a_reason_is_listed_once_and_in_document_order() {
        let xml = "<d><hostdev/><disk type='block'/><hostdev/></d>";
        assert_eq!(locks(xml), vec![LockReason::Hostdev, LockReason::BlockDisk]);
    }

    #[test]
    fn a_locking_element_inside_cdata_or_a_comment_is_only_text() {
        let xml = "<d><a><![CDATA[<hostdev/>]]></a><!-- <hostdev/> --></d>";
        assert_eq!(locks(xml), vec![]);
    }
}
