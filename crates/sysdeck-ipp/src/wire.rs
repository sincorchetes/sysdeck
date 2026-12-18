//! The IPP message of RFC 8010: header, attribute groups, attributes and values.

use crate::limits::{MAX_NAME_BYTES, MAX_TEXT_BYTES, MAX_URI_BYTES};

mod decode;
mod encode;

pub use decode::decode;
pub use encode::encode;

pub(crate) mod tag {
    pub const END_OF_ATTRIBUTES: u8 = 0x03;
    pub const UNSUPPORTED: u8 = 0x10;
    pub const UNKNOWN: u8 = 0x12;
    pub const NO_VALUE: u8 = 0x13;
    pub const INTEGER: u8 = 0x21;
    pub const BOOLEAN: u8 = 0x22;
    pub const ENUM: u8 = 0x23;
    pub const OCTETS: u8 = 0x30;
    pub const DATE_TIME: u8 = 0x31;
    pub const RESOLUTION: u8 = 0x32;
    pub const RANGE: u8 = 0x33;
    pub const BEGIN_COLLECTION: u8 = 0x34;
    pub const TEXT_WITH_LANGUAGE: u8 = 0x35;
    pub const NAME_WITH_LANGUAGE: u8 = 0x36;
    pub const END_COLLECTION: u8 = 0x37;
    pub const MEMBER_NAME: u8 = 0x4A;
}

/// The kind of a value that is text on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringKind {
    Text,
    Name,
    Keyword,
    Uri,
    UriScheme,
    Charset,
    NaturalLanguage,
    MimeType,
}

impl StringKind {
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Text => 0x41,
            Self::Name => 0x42,
            Self::Keyword => 0x44,
            Self::Uri => 0x45,
            Self::UriScheme => 0x46,
            Self::Charset => 0x47,
            Self::NaturalLanguage => 0x48,
            Self::MimeType => 0x49,
        }
    }

    pub(crate) fn from_tag(tag: u8) -> Option<Self> {
        [
            Self::Text,
            Self::Name,
            Self::Keyword,
            Self::Uri,
            Self::UriScheme,
            Self::Charset,
            Self::NaturalLanguage,
            Self::MimeType,
        ]
        .into_iter()
        .find(|kind| kind.tag() == tag)
    }

    /// The most bytes a value of this kind may take.
    pub(crate) fn max_len(self) -> usize {
        match self {
            Self::Text => MAX_TEXT_BYTES,
            Self::Uri => MAX_URI_BYTES,
            _ => MAX_NAME_BYTES,
        }
    }
}

/// A value that says there is no value (RFC 8011 3.5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutOfBand {
    Unsupported,
    Unknown,
    NoValue,
}

/// A member of a collection: a name and its values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub values: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Integer(i32),
    Boolean(bool),
    Enum(i32),
    String(StringKind, String),
    Octets(Vec<u8>),
    DateTime([u8; 11]),
    Resolution {
        cross_feed: i32,
        feed: i32,
        units: u8,
    },
    Range {
        lower: i32,
        upper: i32,
    },
    Collection(Vec<Member>),
    OutOfBand(OutOfBand),
}

impl Value {
    pub fn text(kind: StringKind, text: &str) -> Self {
        Self::String(kind, text.to_owned())
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(_, text) => Some(text),
            _ => None,
        }
    }

    /// An integer or an enum.
    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Self::Integer(n) | Self::Enum(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(b) => Some(*b),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub values: Vec<Value>,
}

impl Attribute {
    pub fn new(name: &str, values: Vec<Value>) -> Self {
        Self {
            name: name.to_owned(),
            values,
        }
    }

    pub fn single(name: &str, value: Value) -> Self {
        Self::new(name, vec![value])
    }

    pub fn string(name: &str, kind: StringKind, text: &str) -> Self {
        Self::single(name, Value::text(kind, text))
    }

    pub fn integer(name: &str, n: i32) -> Self {
        Self::single(name, Value::Integer(n))
    }

    pub fn boolean(name: &str, b: bool) -> Self {
        Self::single(name, Value::Boolean(b))
    }

    pub fn keywords(name: &str, words: &[&str]) -> Self {
        Self::new(
            name,
            words
                .iter()
                .map(|w| Value::text(StringKind::Keyword, w))
                .collect(),
        )
    }

    pub fn first(&self) -> Option<&Value> {
        self.values.first()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Operation,
    Job,
    Printer,
    Unsupported,
    Subscription,
    EventNotification,
    Resource,
    Document,
    System,
}

impl GroupKind {
    pub(crate) fn tag(self) -> u8 {
        match self {
            Self::Operation => 0x01,
            Self::Job => 0x02,
            Self::Printer => 0x04,
            Self::Unsupported => 0x05,
            Self::Subscription => 0x06,
            Self::EventNotification => 0x07,
            Self::Resource => 0x08,
            Self::Document => 0x09,
            Self::System => 0x0A,
        }
    }

    pub(crate) fn from_tag(tag: u8) -> Option<Self> {
        [
            Self::Operation,
            Self::Job,
            Self::Printer,
            Self::Unsupported,
            Self::Subscription,
            Self::EventNotification,
            Self::Resource,
            Self::Document,
            Self::System,
        ]
        .into_iter()
        .find(|kind| kind.tag() == tag)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub kind: GroupKind,
    pub attributes: Vec<Attribute>,
}

impl Group {
    pub fn new(kind: GroupKind, attributes: Vec<Attribute>) -> Self {
        Self { kind, attributes }
    }

    pub fn attribute(&self, name: &str) -> Option<&Attribute> {
        self.attributes.iter().find(|a| a.name == name)
    }
}

/// A request or a response: `code` is the operation id or the status code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub version: (u8, u8),
    pub code: u16,
    pub request_id: u32,
    pub groups: Vec<Group>,
    /// What follows the attributes: the document of a `Print-Job`.
    pub data: Vec<u8>,
}

impl Message {
    pub fn groups_of(&self, kind: GroupKind) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(move |g| g.kind == kind)
    }
}

#[cfg(test)]
mod tests;
