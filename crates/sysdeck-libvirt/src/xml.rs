//! The XML of a domain as libvirt gives it: bounded text, and the hash the pin is made of.

use crate::error::HvError;
use crate::limits::MAX_XML_BYTES;
use sha2::{Digest, Sha256};

/// Which description is wanted. There is no third kind: libvirt's `SECURE` flag, which puts a
/// VNC password in the text, is never asked for, so no secret enters our memory or logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XmlKind {
    /// The configuration of the next boot. The pin hashes this one.
    Inactive,
    /// What runs now (ports, ids): for display only.
    Live,
}

/// At most [`MAX_XML_BYTES`], valid UTF-8 without a NUL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainXml(String);

impl DomainXml {
    pub fn new(bytes: &[u8]) -> Result<Self, HvError> {
        if bytes.len() > MAX_XML_BYTES {
            return Err(HvError::TooLarge {
                what: "the XML of a domain",
                limit: MAX_XML_BYTES,
            });
        }
        if bytes.contains(&0) {
            return Err(HvError::Malformed("a NUL in the XML"));
        }
        let text =
            std::str::from_utf8(bytes).map_err(|_| HvError::Malformed("the XML is not UTF-8"))?;
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// SHA-256 of the text exactly as libvirt gave it.
    pub fn hash(&self) -> XmlHash {
        XmlHash(Sha256::digest(self.0.as_bytes()).into())
    }
}

/// The hash of an inactive XML, for pinning a target (`docs/design/machines.md`, "Anti-TOCTOU").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct XmlHash([u8; 32]);

impl XmlHash {
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_kept_as_it_came() {
        let xml = DomainXml::new(b"<domain/>").unwrap();
        assert_eq!(xml.as_str(), "<domain/>");
        assert_eq!(xml.as_bytes(), b"<domain/>");
    }

    #[test]
    fn the_size_bound_is_exact() {
        let at = vec![b'a'; MAX_XML_BYTES];
        assert!(DomainXml::new(&at).is_ok());
        let over = vec![b'a'; MAX_XML_BYTES + 1];
        assert!(matches!(
            DomainXml::new(&over),
            Err(HvError::TooLarge {
                limit: MAX_XML_BYTES,
                ..
            })
        ));
    }

    #[test]
    fn a_nul_or_bad_utf8_is_malformed() {
        assert!(matches!(
            DomainXml::new(b"<a>\0</a>"),
            Err(HvError::Malformed(_))
        ));
        assert!(matches!(
            DomainXml::new(&[0xff, 0xfe]),
            Err(HvError::Malformed(_))
        ));
    }

    #[test]
    fn the_hash_is_the_sha256_of_the_text_and_follows_every_byte() {
        let empty = DomainXml::new(b"").unwrap().hash();
        assert_eq!(
            empty.as_bytes()[..4],
            [0xe3, 0xb0, 0xc4, 0x42],
            "SHA-256 of the empty text"
        );
        let a = DomainXml::new(b"<domain a='1'/>").unwrap();
        let b = DomainXml::new(b"<domain a='2'/>").unwrap();
        assert_ne!(a.hash(), b.hash());
        assert_eq!(a.hash(), DomainXml::new(b"<domain a='1'/>").unwrap().hash());
    }
}
