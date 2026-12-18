use super::*;
use crate::tree::parse;

const NS: &str = "https://sysdeck.dev/ns/machine/1";

fn tree(xml: &str) -> Node {
    parse(xml.as_bytes()).expect("test xml")
}

fn found(xml: &str) -> Found {
    find(&tree(xml))
}

fn element(attrs: &str) -> String {
    format!("<domain><metadata><sysdeck:machine {attrs}/></metadata></domain>")
}

fn valid(template: Option<Template>) -> Found {
    Found::Valid {
        template,
        slot: (0, 0),
    }
}

#[test]
fn the_one_element_is_read_with_its_template() {
    for (name, template) in [
        ("windows11", Template::Windows11),
        ("linux", Template::Linux),
    ] {
        let xml = element(&format!("xmlns:sysdeck='{NS}' template='{name}'"));
        assert_eq!(found(&xml), valid(Some(template)), "{name}");
        assert_eq!(template_name(template), name);
    }
    assert_eq!(
        found(&element(&format!("xmlns:sysdeck='{NS}'"))),
        valid(None)
    );
}

#[test]
fn a_document_with_nothing_of_ours_is_absent() {
    for xml in [
        "<domain/>",
        "<domain><metadata/></domain>",
        "<domain><metadata><x:a xmlns:x='urn:x'/></metadata></domain>",
        "<domain><metadata><libosinfo:libosinfo xmlns:libosinfo='http://libosinfo.org/xmlns/libvirt/domain/1.0'/></metadata></domain>",
        "<domain><metadata><other:machine xmlns:other='urn:other' template='linux'/></metadata></domain>",
    ] {
        assert_eq!(found(xml), Found::Absent, "{xml}");
    }
}

#[test]
fn foreign_neighbors_do_not_make_it_invalid_and_the_slot_says_where_it_is() {
    let xml = format!(
        "<domain><metadata><x:a xmlns:x='urn:x'/><sysdeck:machine xmlns:sysdeck='{NS}'/></metadata></domain>"
    );
    assert_eq!(
        found(&xml),
        Found::Valid {
            template: None,
            slot: (0, 1)
        }
    );
}

fn look_alikes() -> Vec<String> {
    let one = format!("<sysdeck:machine xmlns:sysdeck='{NS}'/>");
    let wrap = |inner: &str| format!("<domain><metadata>{inner}</metadata></domain>");
    vec![
        // the wrong URI under the right prefix, and the right URI under another prefix
        element("xmlns:sysdeck='https://sysdeck.dev/ns/machine/2'"),
        element("xmlns:sysdeck='https://evil.example/ns/machine/1'"),
        wrap(&format!("<a:machine xmlns:a='{NS}'/>")),
        wrap(&format!("<machine xmlns='{NS}'/>")),
        wrap("<sysdeck:other xmlns:sysdeck='urn:x'/>"),
        // no declaration, an unknown or prefixed attribute
        element("template='linux'"),
        element(&format!("xmlns:sysdeck='{NS}' extra='1'")),
        element(&format!("xmlns:sysdeck='{NS}' sysdeck:template='linux'")),
        element(&format!("xmlns:sysdeck='{NS}' xmlns:other='{NS}'")),
        // bad, huge or look-alike values of the template
        element(&format!("xmlns:sysdeck='{NS}' template='Linux'")),
        element(&format!("xmlns:sysdeck='{NS}' template='linux '")),
        element(&format!("xmlns:sysdeck='{NS}' template=''")),
        element(&format!(
            "xmlns:sysdeck='{NS}' template='{}'",
            "a".repeat(8 * 1024)
        )),
        // children, text, duplicates, another place, a second declaration on the root
        wrap(&format!(
            "<sysdeck:machine xmlns:sysdeck='{NS}'><a/></sysdeck:machine>"
        )),
        wrap(&format!(
            "<sysdeck:machine xmlns:sysdeck='{NS}'>free</sysdeck:machine>"
        )),
        wrap(&format!("{one}{one}")),
        wrap(&format!("{one}<sysdeck:other/>")),
        format!("<domain><metadata>{one}</metadata><metadata>{one}</metadata></domain>"),
        format!("<domain><devices><metadata>{one}</metadata></devices></domain>"),
        format!("<domain>{one}</domain>"),
        format!("<domain xmlns:sysdeck='{NS}'><metadata>{one}</metadata></domain>"),
        format!("<domain><metadata>{one}</metadata><a x='{NS}'/></domain>"),
    ]
}

#[test]
fn every_look_alike_is_invalid() {
    for xml in look_alikes() {
        assert_eq!(found(&xml), Found::Invalid, "{xml:.120}");
    }
}

#[test]
fn the_template_names_are_the_two_of_the_schema() {
    assert_eq!(template_of("windows11"), Some(Template::Windows11));
    assert_eq!(template_of("linux"), Some(Template::Linux));
    assert_eq!(template_of("windows"), None);
}

#[test]
fn a_repeated_attribute_is_refused_even_if_a_parser_let_it_through() {
    let mut node = tree(&format!(
        "<sysdeck:machine xmlns:sysdeck='{NS}' template='linux'/>"
    ));
    assert_eq!(parse_element(&node), Some(Some(Template::Linux)));
    for repeated in [
        ("xmlns:sysdeck", NS),
        ("template", "linux"),
        ("template", "windows11"),
    ] {
        node.attrs
            .push((repeated.0.to_owned(), repeated.1.to_owned()));
        assert_eq!(parse_element(&node), None, "{repeated:?}");
        node.attrs.pop();
    }
    node.attrs.clear();
    node.attrs.push(("template".to_owned(), "linux".to_owned()));
    node.attrs.push(("template".to_owned(), "linux".to_owned()));
    assert_eq!(parse_element(&node), None);
}

#[test]
fn only_a_metadata_holding_just_the_element_is_the_writers() {
    let one = format!("<sysdeck:machine xmlns:sysdeck='{NS}'/>");
    for (xml, slot, only) in [
        (
            format!("<domain><metadata>{one}</metadata></domain>"),
            (0, 0),
            true,
        ),
        (
            format!("<domain><metadata><x:a xmlns:x='urn:x'/>{one}</metadata></domain>"),
            (0, 1),
            false,
        ),
        (
            format!("<domain><metadata>{one}</metadata><metadata/></domain>"),
            (0, 0),
            false,
        ),
        (
            format!("<domain><metadata a='1'>{one}</metadata></domain>"),
            (0, 0),
            false,
        ),
        (
            format!("<domain><metadata>x{one}</metadata></domain>"),
            (0, 0),
            false,
        ),
    ] {
        assert_eq!(is_only_element(&tree(&xml), slot), only, "{xml}");
    }
}
