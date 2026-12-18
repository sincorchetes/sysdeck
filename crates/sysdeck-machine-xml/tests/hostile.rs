mod common;

use common::{LINUX, WINDOWS11, applicable, home};
use sysdeck_machine_xml::limits::{
    MAX_ATTRIBUTES, MAX_DEPTH, MAX_ELEMENTS, MAX_NAME_BYTES, MAX_TEXT_BYTES, MAX_VALUE_BYTES,
    MAX_XML_BYTES,
};
use sysdeck_machine_xml::{XmlError, read_domain, to_xml};

fn domain(inner: &str) -> String {
    format!("<domain><name>a</name>{inner}</domain>")
}

fn err(xml: &str) -> XmlError {
    read_domain(xml.as_bytes()).expect_err("must be refused")
}

#[test]
fn a_doctype_is_refused_so_no_entity_is_ever_defined() {
    let laughs = "<?xml version='1.0'?><!DOCTYPE lolz [<!ENTITY lol 'lol'><!ENTITY lol2 '&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;'>]><domain><name>&lol2;</name></domain>";
    assert_eq!(err(laughs), XmlError::Doctype);
    let external =
        "<!DOCTYPE d [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><domain><name>&x;</name></domain>";
    assert_eq!(err(external), XmlError::Doctype);
    assert_eq!(
        err("<!DOCTYPE domain SYSTEM 'http://x/y.dtd'><domain/>"),
        XmlError::Doctype
    );
}

#[test]
fn undefined_and_custom_entities_are_refused() {
    assert_eq!(
        err(&domain("<description>&lol;</description>")),
        XmlError::Entity
    );
    assert_eq!(err(&domain("<description a='&lol;'/>")), XmlError::Entity);
    assert_eq!(
        err(&domain("<description>&#0;</description>")),
        XmlError::Entity
    );
}

#[test]
fn the_five_predefined_entities_expand_once_and_never_again() {
    let xml = "<domain><name>a</name><description>&amp;lt; &lt; &gt; &quot; &apos; &#65;</description><memory unit='GiB'>1</memory><vcpu>1</vcpu><os><type machine='q35'>hvm</type></os></domain>";
    let read = read_domain(xml.as_bytes()).expect("reads");
    assert_eq!(read.profile.description.as_str(), "&lt; < > \" ' A");
}

#[test]
fn cdata_is_text_and_hides_nothing() {
    let xml = domain("<description><![CDATA[<hostdev/><qemu:commandline/>]]></description>");
    let tree = read_domain(xml.as_bytes());
    assert!(matches!(tree, Err(XmlError::Missing("memory"))), "{tree:?}");
    let full = "<domain><name>a</name><description><![CDATA[<hostdev/>]]></description><memory unit='GiB'>1</memory><vcpu>1</vcpu><os><type machine='q35'>hvm</type></os></domain>";
    let read = read_domain(full.as_bytes()).expect("reads");
    assert!(read.exportable());
    assert_eq!(read.profile.description.as_str(), "<hostdev/>");
}

#[test]
fn bytes_that_are_not_utf8_or_are_control_characters_are_refused() {
    assert_eq!(
        read_domain(b"<domain><name>\xff\xfe</name></domain>").map(|_| ()),
        Err(XmlError::NotUtf8)
    );
    for bad in ["\0", "\u{1}", "\u{7f}", "\u{85}", "\u{202e}", "\u{2066}"] {
        assert_eq!(
            err(&domain(&format!("<description>{bad}</description>"))),
            XmlError::ControlCharacter,
            "{bad:?}"
        );
        assert_eq!(
            err(&domain(&format!("<x a='{bad}'/>"))),
            XmlError::ControlCharacter,
            "{bad:?}"
        );
    }
    let allowed = "<domain><name>a</name><description>tab\there\nnewline\r</description></domain>";
    assert_eq!(err(allowed), XmlError::Missing("memory"));
}

#[test]
fn processing_instructions_and_stray_content_are_refused() {
    assert_eq!(
        err("<domain><?php x ?></domain>"),
        XmlError::ProcessingInstruction
    );
    for xml in [
        "",
        "   ",
        "text",
        "<domain/><domain/>",
        "<domain>",
        "<domain></other>",
        "</domain>",
        "<domain/>x",
        "<a b='1' b='2'/>",
    ] {
        assert_eq!(err(xml), XmlError::Malformed, "{xml:?}");
    }
}

#[test]
fn every_bound_is_enforced_exactly() {
    let big = "a".repeat(MAX_XML_BYTES + 1);
    assert_eq!(
        read_domain(big.as_bytes()).map(|_| ()),
        Err(XmlError::TooLarge)
    );

    let nested = |depth: usize| format!("{}x{}", "<a>".repeat(depth), "</a>".repeat(depth));
    assert_eq!(err(&nested(MAX_DEPTH + 1)), XmlError::TooDeep);
    assert_eq!(err(&nested(MAX_DEPTH)), XmlError::NotADomain);
    assert_eq!(err(&nested(100_000)), XmlError::TooDeep);

    let many = |n: usize| format!("<domain>{}</domain>", "<a/>".repeat(n));
    assert_eq!(err(&many(MAX_ELEMENTS)), XmlError::TooMany("elements"));
    assert_ne!(err(&many(MAX_ELEMENTS - 1)), XmlError::TooMany("elements"));

    let attrs = |n: usize| {
        let list: String = (0..n).map(|i| format!(" k{i}='v'")).collect();
        format!("<domain{list}/>")
    };
    assert_eq!(
        err(&attrs(MAX_ATTRIBUTES + 1)),
        XmlError::TooMany("attributes")
    );
    assert_ne!(err(&attrs(MAX_ATTRIBUTES)), XmlError::TooMany("attributes"));

    let value = |n: usize| format!("<domain a='{}'/>", "v".repeat(n));
    assert_eq!(
        err(&value(MAX_VALUE_BYTES + 1)),
        XmlError::TooLong("attribute value")
    );
    assert_ne!(
        err(&value(MAX_VALUE_BYTES)),
        XmlError::TooLong("attribute value")
    );

    let name = |n: usize| format!("<{}/>", "n".repeat(n));
    assert_eq!(err(&name(MAX_NAME_BYTES + 1)), XmlError::TooLong("name"));
    assert_ne!(err(&name(MAX_NAME_BYTES)), XmlError::TooLong("name"));

    let text = |n: usize| format!("<domain>{}</domain>", "t".repeat(n));
    assert_eq!(err(&text(MAX_TEXT_BYTES + 1)), XmlError::TooLong("text"));
    assert_ne!(err(&text(MAX_TEXT_BYTES)), XmlError::TooLong("text"));
}

#[test]
fn the_total_of_attributes_is_bounded_across_elements() {
    let element = format!(
        "<a{}/>",
        (0..MAX_ATTRIBUTES)
            .map(|i| format!(" k{i}='v'"))
            .collect::<String>()
    );
    let xml = format!("<domain>{}</domain>", element.repeat(800));
    assert_eq!(err(&xml), XmlError::TooMany("attributes"));
}

#[test]
fn a_huge_declared_number_allocates_nothing() {
    let xml =
        domain("<memory unit='KiB'>99999999999999999999999999</memory><vcpu>4294967296</vcpu>");
    assert!(read_domain(xml.as_bytes()).is_err());
    let vcpus = format!(
        "<domain><name>a</name><memory>1048576</memory><vcpu>{}</vcpu><os><type machine='q35'/></os></domain>",
        u32::MAX
    );
    assert!(read_domain(vcpus.as_bytes()).is_err());
}

#[test]
fn truncating_and_flipping_a_real_document_never_panics() {
    let xml = to_xml(&applicable(WINDOWS11), &home()).expect("xml");
    let bytes = xml.as_bytes();
    for cut in 0..bytes.len() {
        let _ = read_domain(&bytes[..cut]);
    }
    for at in (0..bytes.len()).step_by(3) {
        for with in [0u8, b'<', b'&', 0xff, b'\''] {
            let mut copy = bytes.to_vec();
            copy[at] = with;
            let _ = read_domain(&copy);
        }
    }
    let linux = to_xml(&applicable(LINUX), &home()).expect("xml");
    for cut in (0..linux.len()).step_by(7) {
        let _ = read_domain(&linux.as_bytes()[..cut]);
    }
}
