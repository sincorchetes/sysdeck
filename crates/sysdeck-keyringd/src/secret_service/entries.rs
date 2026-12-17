//! An entry of the vault as an item of the Secret Service, and back. The vault only takes
//! attribute names in `a-z0-9._-`, and the specification has names such as `xdg:schema`, so the
//! attributes of an item made by a program are kept as one JSON object in one vault attribute.

use std::collections::{BTreeMap, HashMap};

use sysdeck_vault::limits::MAX_ATTRIBUTE_VALUE;

use super::error::Failure;
use crate::state::Detail;

/// The vault attribute that holds the attributes of an item made through the Secret Service.
pub const ATTRIBUTES: &str = "ss.attrs";
/// The vault attribute that holds its content type.
pub const CONTENT_TYPE: &str = "ss.type";
pub const DEFAULT_TYPE: &str = "text/plain";
/// What `Item.Type` says when the attributes do not name a schema.
pub const GENERIC_SCHEMA: &str = "org.freedesktop.Secret.Generic";
const SCHEMA: &str = "xdg:schema";
const MOST_ATTRIBUTES: usize = 32;
const MOST_NAME: usize = 256;
const MOST_VALUE: usize = 1024;
const MOST_TYPE: usize = 128;

/// An item as a client sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub id: String,
    pub label: String,
    pub attributes: BTreeMap<String, String>,
    pub content_type: String,
    pub created: u64,
    pub modified: u64,
}

impl View {
    pub fn of(detail: Detail) -> Self {
        let held = detail.item.attributes;
        let own = held
            .get(ATTRIBUTES)
            .and_then(|text| serde_json::from_str::<BTreeMap<String, String>>(text).ok());
        // An entry of the panel has its own attributes (`user`, `url`), shown as they are.
        let attributes = own.unwrap_or_else(|| {
            held.iter()
                .filter(|(name, _)| !name.starts_with("ss."))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        });
        Self {
            id: detail.item.id,
            label: detail.item.name,
            attributes,
            content_type: held
                .get(CONTENT_TYPE)
                .cloned()
                .unwrap_or_else(|| DEFAULT_TYPE.to_owned()),
            created: detail.created,
            modified: detail.changed,
        }
    }

    /// Whether every attribute of the query is the item's. An empty query is every item.
    pub fn matches(&self, query: &HashMap<String, String>) -> bool {
        query
            .iter()
            .all(|(name, value)| self.attributes.get(name) == Some(value))
    }

    /// Whether the attributes are these and no others: what `replace` looks for.
    pub fn is_exactly(&self, attributes: &HashMap<String, String>) -> bool {
        self.attributes.len() == attributes.len() && self.matches(attributes)
    }

    /// What `Item.Type` says: the schema that libsecret put in the attributes.
    pub fn schema(&self) -> String {
        self.attributes
            .get(SCHEMA)
            .cloned()
            .unwrap_or_else(|| GENERIC_SCHEMA.to_owned())
    }
}

fn invalid(what: &str) -> Failure {
    Failure::InvalidArgs(format!("not allowed: {what}"))
}

fn is_plain(text: &str, most: usize) -> bool {
    text.len() <= most && !text.chars().any(char::is_control)
}

/// What the vault keeps for an item with these attributes and content type: the attributes of
/// the vault entry. Everything that came from the program is bounded here.
pub fn encode(
    attributes: &HashMap<String, String>,
    content_type: &str,
) -> Result<BTreeMap<String, String>, Failure> {
    let bounded = attributes.len() <= MOST_ATTRIBUTES
        && attributes.iter().all(|(name, value)| {
            !name.is_empty() && is_plain(name, MOST_NAME) && is_plain(value, MOST_VALUE)
        });
    if !bounded {
        return Err(invalid("attributes"));
    }
    if !is_plain(content_type, MOST_TYPE) {
        return Err(invalid("content type"));
    }
    let sorted: BTreeMap<&String, &String> = attributes.iter().collect();
    let text = serde_json::to_string(&sorted).map_err(|_| invalid("attributes"))?;
    if text.len() > MAX_ATTRIBUTE_VALUE {
        return Err(invalid("attributes"));
    }
    let content_type = if content_type.is_empty() {
        DEFAULT_TYPE
    } else {
        content_type
    };
    Ok(BTreeMap::from([
        (ATTRIBUTES.to_owned(), text),
        (CONTENT_TYPE.to_owned(), content_type.to_owned()),
    ]))
}

/// Puts a new content type in the vault attributes of an item, if one was sent.
pub fn set_content_type(
    attributes: &mut BTreeMap<String, String>,
    content_type: &str,
) -> Result<(), Failure> {
    if !is_plain(content_type, MOST_TYPE) {
        return Err(invalid("content type"));
    }
    if !content_type.is_empty() && attributes.contains_key(ATTRIBUTES) {
        attributes.insert(CONTENT_TYPE.to_owned(), content_type.to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
