//! The one `<metadata>` element that sysdeck owns (`docs/design/machines.md`, Decision 18).
//!
//! `<metadata><sysdeck:machine xmlns:sysdeck="https://sysdeck.dev/ns/machine/1" template="..."/>`
//! carries the template of the profile, which the rest of the XML does not say. It is read
//! and written under ONE namespace, with ONE prefix, and nothing else: no children, no text,
//! no other attribute. Anything else that names the namespace, or uses the prefix, is not
//! this element and is reported as `Invalid`: the writer refuses it and the reader locks the
//! machine. Elements of other namespaces are not ours and are left to their own rules.

use crate::tree::Node;
use sysdeck_machine_spec::Template;

/// The namespace of the element. A new shape of the element is a new version in this URI.
pub const METADATA_NAMESPACE: &str = "https://sysdeck.dev/ns/machine/1";
const ELEMENT: &str = "sysdeck:machine";
const DECLARATION: &str = "xmlns:sysdeck";
/// Any text of an attribute with this inside names a namespace of ours, exact or not.
const OWN_HOST: &str = "sysdeck.dev/ns/";

/// What a document says about the metadata of sysdeck.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// Nothing of ours anywhere.
    Absent,
    /// The one element, well formed. `slot` is `(metadata, machine)` as child indexes.
    Valid {
        template: Option<Template>,
        slot: (usize, usize),
    },
    /// Something of ours that is not exactly the one element: duplicated, in another place,
    /// with another URI or prefix, with extra attributes or children.
    Invalid,
}

pub const fn template_name(template: Template) -> &'static str {
    match template {
        Template::Windows11 => "windows11",
        Template::Linux => "linux",
    }
}

fn template_of(name: &str) -> Option<Template> {
    [Template::Windows11, Template::Linux]
        .into_iter()
        .find(|template| template_name(*template) == name)
}

fn is_ours(node: &Node) -> bool {
    node.name.starts_with("sysdeck:")
        || node
            .attrs
            .iter()
            .any(|(key, value)| key.starts_with("xmlns:sysdeck") || value.contains(OWN_HOST))
}

fn slots(domain: &Node) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (i, metadata) in domain.children.iter().enumerate() {
        if metadata.name != "metadata" {
            continue;
        }
        for (j, child) in metadata.children.iter().enumerate() {
            if child.name == ELEMENT {
                found.push((i, j));
            }
        }
    }
    found
}

/// How many nodes of the document are ours, not counting the one valid element itself.
fn ours_outside(node: &Node, element: Option<&Node>) -> usize {
    if element.is_some_and(|skipped| std::ptr::eq(node, skipped)) {
        return 0;
    }
    let inside: usize = node
        .children
        .iter()
        .map(|child| ours_outside(child, element))
        .sum();
    usize::from(is_ours(node)) + inside
}

/// The template of an element that is exactly `sysdeck:machine` in our namespace.
fn parse_element(element: &Node) -> Option<Option<Template>> {
    if !element.children.is_empty() || !element.text.trim().is_empty() {
        return None;
    }
    let (mut declared, mut template) = (false, None);
    for (key, value) in &element.attrs {
        match key.as_str() {
            DECLARATION if value == METADATA_NAMESPACE && !declared => declared = true,
            "template" if template.is_none() => template = Some(template_of(value)?),
            _ => return None,
        }
    }
    declared.then_some(template)
}

/// Looks for the metadata of sysdeck in a whole domain.
pub fn find(domain: &Node) -> Found {
    let slots = slots(domain);
    match slots.as_slice() {
        [] if ours_outside(domain, None) == 0 => Found::Absent,
        [slot] => {
            let element = &domain.children[slot.0].children[slot.1];
            match parse_element(element) {
                Some(template) if ours_outside(domain, Some(element)) == 0 => Found::Valid {
                    template,
                    slot: *slot,
                },
                _ => Found::Invalid,
            }
        }
        _ => Found::Invalid,
    }
}

/// Whether `<metadata>` holds that element and nothing else: what the writer may produce.
pub fn is_only_element(domain: &Node, slot: (usize, usize)) -> bool {
    let metadata = &domain.children[slot.0];
    metadata.attrs.is_empty()
        && metadata.text.trim().is_empty()
        && metadata.children.len() == 1
        && domain
            .children
            .iter()
            .filter(|c| c.name == "metadata")
            .count()
            == 1
}

#[cfg(test)]
#[path = "metadata_tests.rs"]
mod tests;
