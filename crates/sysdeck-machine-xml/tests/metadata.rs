//! The metadata of sysdeck: the template written and read back, and every way to fake it.

mod common;

use common::{LINUX, WINDOWS11, applicable, home, host};
use sysdeck_machine_spec::{Loaded, Template, check};
use sysdeck_machine_xml::{
    LockReason, METADATA_NAMESPACE, ReadDomain, XmlError, read_domain, to_xml, verify,
};

const NS: &str = METADATA_NAMESPACE;

fn xml_of(toml: &str) -> String {
    to_xml(&applicable(toml), &home()).expect("xml")
}

fn read(xml: &str) -> ReadDomain {
    read_domain(xml.as_bytes()).expect("reads")
}

fn without_template(toml: &str) -> String {
    toml.lines()
        .filter(|line| !line.starts_with("template ="))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A document with no metadata of ours, to put a made-up one in.
fn plain() -> String {
    xml_of(&without_template(LINUX))
}

fn with_metadata(xml: &str, metadata: &str) -> String {
    let at = xml.find("<memory").expect("memory");
    format!("{}{metadata}{}", &xml[..at], &xml[at..])
}

fn faked(ns: &str, attrs: &str) -> String {
    let element = format!("<sysdeck:machine xmlns:sysdeck=\"{ns}\" {attrs}/>");
    with_metadata(&plain(), &format!("<metadata>{element}</metadata>"))
}

#[test]
fn the_namespace_is_the_documented_constant() {
    assert_eq!(NS, "https://sysdeck.dev/ns/machine/1");
}

#[test]
fn the_template_goes_into_one_metadata_element_and_comes_back() {
    for (toml, template) in [(WINDOWS11, Template::Windows11), (LINUX, Template::Linux)] {
        let xml = xml_of(toml);
        assert_eq!(xml.matches("<metadata>").count(), 1, "{xml}");
        assert_eq!(xml.matches("<sysdeck:machine").count(), 1);
        assert_eq!(xml.matches(NS).count(), 1);
        let back = read(&xml);
        assert_eq!(back.profile.template, Some(template));
        assert!(back.exportable());
        assert_eq!(back.unmapped, Vec::<String>::new());
    }
}

#[test]
fn a_profile_without_template_writes_no_metadata() {
    let xml = plain();
    assert!(!xml.contains("metadata") && !xml.contains("xmlns"), "{xml}");
    assert_eq!(read(&xml).profile.template, None);
}

#[test]
fn a_localtime_clock_no_longer_means_windows() {
    let xml =
        xml_of(&without_template(WINDOWS11)).replace("offset=\"utc\"", "offset=\"localtime\"");
    assert!(xml.contains("offset=\"localtime\""), "{xml}");
    let back = read(&xml);
    assert_eq!(back.profile.template, None);
    assert_eq!(back.unmapped, Vec::<String>::new());
}

#[test]
fn the_template_survives_profile_to_xml_to_profile_to_xml() {
    for toml in [WINDOWS11, LINUX] {
        let first = xml_of(toml);
        let draft = check(read(&first).profile, &host()).expect("checks");
        let Loaded::Applicable(again) = Loaded::of(draft) else {
            panic!("a draft");
        };
        assert_eq!(to_xml(&again, &home()).expect("xml"), first);
    }
}

#[test]
fn a_hand_made_valid_element_is_read_and_a_second_one_locks() {
    let good = faked(NS, "template=\"windows11\"");
    assert_eq!(read(&good).profile.template, Some(Template::Windows11));
    assert_eq!(verify(&good), Ok(()));
    let second = format!("<metadata><sysdeck:machine xmlns:sysdeck=\"{NS}\"/></metadata>");
    let twice = with_metadata(&good, &second);
    let back = read(&twice);
    assert_eq!(back.locked, vec![LockReason::SysdeckMetadata]);
    assert_eq!(back.profile.template, None);
    assert!(matches!(verify(&twice), Err(XmlError::Forbidden(_))));
}

#[test]
fn look_alikes_lock_the_machine_and_the_second_check_refuses_them() {
    let other_prefix =
        format!("<metadata><other:machine xmlns:other=\"{NS}\" template=\"linux\"/></metadata>");
    let child = format!(
        "<metadata><sysdeck:machine xmlns:sysdeck=\"{NS}\"><a/></sysdeck:machine></metadata>"
    );
    let cases = [
        faked("https://sysdeck.dev/ns/machine/2", ""),
        faked("https://sysdeck.dev.evil.example/ns/machine/1", ""),
        faked(NS, "template=\"windows11\" extra=\"1\""),
        faked(NS, "template=\"Windows11\""),
        faked(NS, &format!("template=\"{}\"", "w".repeat(8 * 1024))),
        with_metadata(&plain(), &other_prefix),
        with_metadata(&plain(), &child),
    ];
    for xml in cases {
        let back = read(&xml);
        assert_eq!(back.locked, vec![LockReason::SysdeckMetadata], "{xml:.300}");
        assert_eq!(back.profile.template, None);
        assert!(matches!(verify(&xml), Err(XmlError::Forbidden(_))));
    }
}

#[test]
fn a_repeated_attribute_is_not_xml_at_all() {
    let xml = faked(NS, "template=\"linux\" template=\"linux\"");
    assert_eq!(read_domain(xml.as_bytes()), Err(XmlError::Malformed));
}

#[test]
fn entity_tricks_do_not_make_an_element_of_ours() {
    let doctype = format!(
        "<!DOCTYPE d [<!ENTITY ns \"{NS}\">]><domain><metadata><sysdeck:machine xmlns:sysdeck=\"&ns;\"/></metadata></domain>"
    );
    assert_eq!(read_domain(doctype.as_bytes()), Err(XmlError::Doctype));
    assert_eq!(
        read_domain(faked("&ns;", "").as_bytes()),
        Err(XmlError::Entity)
    );
    let refs = faked(
        "https://sysdeck.dev/ns/machine/&#49;",
        "template=\"&#108;inux\"",
    );
    let back = read(&refs);
    assert_eq!(back.profile.template, Some(Template::Linux));
    assert_eq!(back.locked, vec![]);
}

#[test]
fn foreign_metadata_is_listed_and_the_second_check_refuses_it() {
    let foreign = "<metadata><libosinfo:libosinfo xmlns:libosinfo=\"http://libosinfo.org/xmlns/libvirt/domain/1.0\"/></metadata>";
    let xml = with_metadata(&plain(), foreign);
    let back = read(&xml);
    assert_eq!(back.locked, vec![]);
    assert!(back.unmapped.iter().any(|p| p.ends_with("/metadata")));
    assert!(verify(&xml).is_err());
}
