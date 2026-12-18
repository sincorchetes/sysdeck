//! A thin layer over the writer of `quick-xml`: names are literals of this crate, every value
//! goes through the library's escaping. Nothing in the crate builds XML by joining strings.

use crate::error::XmlError;
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

pub struct Out {
    writer: Writer<Vec<u8>>,
}

pub type Attrs<'a> = &'a [(&'a str, &'a str)];

impl Out {
    pub fn new() -> Self {
        Self {
            writer: Writer::new_with_indent(Vec::new(), b' ', 2),
        }
    }

    fn event(&mut self, event: Event<'_>) -> Result<(), XmlError> {
        self.writer
            .write_event(event)
            .map_err(|_| XmlError::Invalid("output"))
    }

    pub fn open(&mut self, name: &str, attrs: Attrs<'_>) -> Result<(), XmlError> {
        let start = BytesStart::new(name).with_attributes(attrs.iter().copied());
        self.event(Event::Start(start))
    }

    pub fn close(&mut self, name: &str) -> Result<(), XmlError> {
        self.event(Event::End(BytesEnd::new(name)))
    }

    pub fn empty(&mut self, name: &str, attrs: Attrs<'_>) -> Result<(), XmlError> {
        let start = BytesStart::new(name).with_attributes(attrs.iter().copied());
        self.event(Event::Empty(start))
    }

    /// `<name attrs>text</name>`, the text escaped.
    pub fn text(&mut self, name: &str, attrs: Attrs<'_>, text: &str) -> Result<(), XmlError> {
        self.open(name, attrs)?;
        self.event(Event::Text(BytesText::new(text)))?;
        self.close(name)
    }

    pub fn finish(self) -> Result<String, XmlError> {
        String::from_utf8(self.writer.into_inner()).map_err(|_| XmlError::NotUtf8)
    }
}
