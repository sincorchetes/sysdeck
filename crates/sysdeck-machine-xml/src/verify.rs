//! The second check of the writer: the text that is about to leave is read back with the
//! bounded parser and must hold nothing the closed schema forbids, whatever the first part did.
//!
//! Refused: any `<hostdev>`, any namespace (so the whole `qemu` namespace and its
//! `<qemu:commandline>`) and any `<metadata>`, except the one element of sysdeck, exactly as
//! `crate::metadata` defines it and alone in its `<metadata>`, hooks and scripts, `<seclabel>` (the default confinement stays on),
//! `<launchSecurity>`, `<sysinfo>`, `ethernet` cards and disks of type `block`.

use crate::error::XmlError;
use crate::metadata::{Found, find, is_only_element};
use crate::tree::{Node, parse};

const FORBIDDEN_ELEMENTS: [(&str, &str); 9] = [
    ("hostdev", "a host device"),
    ("commandline", "a QEMU command line"),
    ("script", "a script"),
    ("hook", "a hook"),
    ("hooks", "a hook"),
    ("seclabel", "a security label"),
    ("launchSecurity", "launch security"),
    ("sysinfo", "host information"),
    ("metadata", "free XML"),
];

/// Reads the produced document back and refuses what must never be written.
pub fn verify(xml: &str) -> Result<(), XmlError> {
    let mut root = parse(xml.as_bytes())?;
    match find(&root) {
        Found::Absent => {}
        Found::Valid { slot, .. } if is_only_element(&root, slot) => {
            root.children.remove(slot.0);
        }
        _ => {
            return Err(XmlError::Forbidden(
                "metadata that is not the one of sysdeck",
            ));
        }
    }
    scan(&root)
}

fn scan(node: &Node) -> Result<(), XmlError> {
    if node.name.contains(':') {
        return Err(XmlError::Forbidden("a namespace"));
    }
    if let Some((_, what)) = FORBIDDEN_ELEMENTS
        .iter()
        .find(|(name, _)| *name == node.name)
    {
        return Err(XmlError::Forbidden(what));
    }
    if node
        .attrs
        .iter()
        .any(|(key, _)| key.contains(':') || key.starts_with("xmlns"))
    {
        return Err(XmlError::Forbidden("a namespace"));
    }
    let kind = node.attr("type");
    if (node.name == "disk" && kind == Some("block"))
        || (node.name == "interface" && kind == Some("ethernet"))
        || (node.name == "source" && node.attr("dev").is_some_and(|d| d.starts_with("/dev")))
    {
        return Err(XmlError::Forbidden("a host device path"));
    }
    node.children.iter().try_for_each(scan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(xml: &str) -> bool {
        matches!(verify(xml), Err(XmlError::Forbidden(_)))
    }

    #[test]
    fn a_clean_domain_passes() {
        assert_eq!(verify("<domain type='kvm'><name>a</name></domain>"), Ok(()));
    }

    #[test]
    fn each_forbidden_element_is_refused_at_any_depth() {
        for name in FORBIDDEN_ELEMENTS.map(|(name, _)| name) {
            let xml = format!("<domain><devices><a><{name}/></a></devices></domain>");
            assert!(refused(&xml), "{name}");
        }
    }

    #[test]
    fn namespaces_are_refused_in_elements_and_attributes() {
        assert!(refused(
            "<domain xmlns:qemu='http://libvirt.org/schemas/domain/qemu/1.0'/>"
        ));
        assert!(refused("<domain><qemu:commandline/></domain>"));
        assert!(refused("<domain><a q:b='1'/></domain>"));
        assert!(refused("<domain xmlns='urn:x'/>"));
    }

    #[test]
    fn host_paths_and_ethernet_cards_are_refused() {
        assert!(refused("<domain><disk type='block'/></domain>"));
        assert!(refused("<domain><interface type='ethernet'/></domain>"));
        assert!(refused("<domain><source dev='/dev/sda'/></domain>"));
        assert_eq!(verify("<domain><source dev='eth0'/></domain>"), Ok(()));
        assert_eq!(verify("<domain><disk type='file'/></domain>"), Ok(()));
    }

    const NS: &str = "https://sysdeck.dev/ns/machine/1";

    #[test]
    fn only_the_one_element_of_sysdeck_may_stand_in_metadata() {
        let one = format!("<sysdeck:machine xmlns:sysdeck='{NS}' template='linux'/>");
        assert_eq!(
            verify(&format!("<domain><metadata>{one}</metadata></domain>")),
            Ok(())
        );
        for xml in [
            format!("<domain><metadata>{one}{one}</metadata></domain>"),
            format!("<domain><metadata>{one}</metadata><metadata>{one}</metadata></domain>"),
            format!("<domain><metadata>{one}<x:a xmlns:x='urn:x'/></metadata></domain>"),
            format!("<domain><metadata>{one}<b/></metadata></domain>"),
            format!("<domain><metadata a='1'>{one}</metadata></domain>"),
            format!("<domain><devices><metadata>{one}</metadata></devices></domain>"),
            format!("<domain><metadata>{one}</metadata><x:a xmlns:x='urn:x'/></domain>"),
            "<domain><metadata><x:a xmlns:x='urn:x'/></metadata></domain>".to_owned(),
            "<domain><metadata/></domain>".to_owned(),
            format!(
                "<domain><metadata><sysdeck:machine xmlns:sysdeck='{NS}2'/></metadata></domain>"
            ),
            format!("<domain><metadata><a:machine xmlns:a='{NS}'/></metadata></domain>"),
        ] {
            assert!(refused(&xml), "{xml}");
        }
    }

    #[test]
    fn what_cannot_be_read_back_is_an_error() {
        assert_eq!(verify("<domain>"), Err(XmlError::Malformed));
    }
}
