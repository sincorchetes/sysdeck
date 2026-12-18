//! The bounded parse of a document into a small tree that the reader consumes piece by piece.
//!
//! Refused here, before any meaning is read: a size over the bound, bytes that are not UTF-8,
//! control and bidirectional characters, a DOCTYPE (so no entity is ever defined and none is
//! external), processing instructions, every entity but the five predefined and character
//! references, depth, element, attribute and text bounds. Nothing is allocated from a number
//! the document declares.

use crate::error::XmlError;
use crate::limits::{
    MAX_ATTRIBUTES, MAX_DEPTH, MAX_ELEMENTS, MAX_NAME_BYTES, MAX_TEXT_BYTES, MAX_TOTAL_ATTRIBUTES,
    MAX_VALUE_BYTES, MAX_XML_BYTES,
};
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::reader::Reader;

/// An element. `taken` is set when the reader consumed it; what is left is reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Self>,
    pub text: String,
    pub taken: bool,
}

#[derive(Default)]
struct Budget {
    elements: usize,
    attributes: usize,
}

fn is_forbidden_char(c: char) -> bool {
    (c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
        || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn bounded_name(name: &str) -> Result<String, XmlError> {
    if name.len() > MAX_NAME_BYTES {
        return Err(XmlError::TooLong("name"));
    }
    Ok(name.to_owned())
}

fn open(start: &BytesStart<'_>, budget: &mut Budget) -> Result<Node, XmlError> {
    budget.elements += 1;
    if budget.elements > MAX_ELEMENTS {
        return Err(XmlError::TooMany("elements"));
    }
    let mut attrs = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| XmlError::Malformed)?;
        budget.attributes += 1;
        if attrs.len() >= MAX_ATTRIBUTES || budget.attributes > MAX_TOTAL_ATTRIBUTES {
            return Err(XmlError::TooMany("attributes"));
        }
        let value = attribute
            .normalized_value_with(quick_xml::XmlVersion::Implicit1_0, 1, |_| None)
            .map_err(|_| XmlError::Entity)?;
        if value.len() > MAX_VALUE_BYTES {
            return Err(XmlError::TooLong("attribute value"));
        }
        if value.chars().any(is_forbidden_char) {
            return Err(XmlError::ControlCharacter);
        }
        attrs.push((
            bounded_name(attribute.key.into_inner())?,
            value.into_owned(),
        ));
    }
    Ok(Node {
        name: bounded_name(start.name().into_inner())?,
        attrs,
        children: Vec::new(),
        text: String::new(),
        taken: false,
    })
}

fn append(node: &mut Node, text: &str) -> Result<(), XmlError> {
    if text.chars().any(is_forbidden_char) {
        return Err(XmlError::ControlCharacter);
    }
    if node.text.len() + text.len() > MAX_TEXT_BYTES {
        return Err(XmlError::TooLong("text"));
    }
    node.text.push_str(text);
    Ok(())
}

fn reference(content: &BytesRef<'_>) -> Result<char, XmlError> {
    if content.is_char_ref() {
        let resolved = content.resolve_char_ref().map_err(|_| XmlError::Entity)?;
        return resolved.ok_or(XmlError::Entity);
    }
    match &*content.xml10_content() {
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "amp" => Ok('&'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        _ => Err(XmlError::Entity),
    }
}

/// Parses a whole document and gives its root.
pub fn parse(bytes: &[u8]) -> Result<Node, XmlError> {
    if bytes.len() > MAX_XML_BYTES {
        return Err(XmlError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| XmlError::NotUtf8)?;
    if text.chars().any(is_forbidden_char) {
        return Err(XmlError::ControlCharacter);
    }
    let mut reader = Reader::from_str(text);
    let mut budget = Budget::default();
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    loop {
        let event = reader.read_event().map_err(|_| XmlError::Malformed)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(XmlError::Doctype),
            Event::PI(_) => return Err(XmlError::ProcessingInstruction),
            Event::Decl(_) | Event::Comment(_) => {}
            Event::Start(start) => {
                if root.is_some() || stack.len() >= MAX_DEPTH {
                    return Err(if root.is_some() {
                        XmlError::Malformed
                    } else {
                        XmlError::TooDeep
                    });
                }
                stack.push(open(&start, &mut budget)?);
            }
            Event::Empty(start) => {
                let node = open(&start, &mut budget)?;
                close(node, &mut stack, &mut root)?;
            }
            Event::End(_) => {
                let node = stack.pop().ok_or(XmlError::Malformed)?;
                close(node, &mut stack, &mut root)?;
            }
            Event::Text(t) => text_into(&mut stack, &t.xml10_content())?,
            Event::CData(c) => text_into(&mut stack, &c.xml10_content())?,
            Event::GeneralRef(r) => text_into(&mut stack, &reference(&r)?.to_string())?,
        }
    }
    match (stack.is_empty(), root) {
        (true, Some(root)) => Ok(root),
        _ => Err(XmlError::Malformed),
    }
}

fn close(node: Node, stack: &mut [Node], root: &mut Option<Node>) -> Result<(), XmlError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    } else {
        return Err(XmlError::Malformed);
    }
    Ok(())
}

/// Text is kept only inside an element; outside the root only white space may stand.
fn text_into(stack: &mut [Node], text: &str) -> Result<(), XmlError> {
    match stack.last_mut() {
        Some(node) => append(node, text),
        None if text.trim().is_empty() => Ok(()),
        None => Err(XmlError::Malformed),
    }
}

impl Node {
    /// Takes the first child with this name, marking it consumed.
    pub fn take_child(&mut self, name: &str) -> Option<&mut Self> {
        let child = self
            .children
            .iter_mut()
            .find(|c| !c.taken && c.name == name)?;
        child.taken = true;
        Some(child)
    }

    /// Removes and gives an attribute.
    pub fn take_attr(&mut self, name: &str) -> Option<String> {
        let index = self.attrs.iter().position(|(key, _)| key == name)?;
        Some(self.attrs.remove(index).1)
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The text of a leaf, trimmed.
    pub fn content(&self) -> &str {
        self.text.trim()
    }
}
