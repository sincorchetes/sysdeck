//! The one error of the crate. Messages never echo the document: it is untrusted.

use std::fmt;
use sysdeck_machine_spec::SpecError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    TooLarge,
    NotUtf8,
    /// A control character other than tab and line breaks, or a bidirectional override.
    ControlCharacter,
    /// Not well formed: unclosed or crossed tags, bad attributes, text outside the root.
    Malformed,
    /// `<!DOCTYPE>`: no DTD, so no entities and no external entities.
    Doctype,
    /// A reference to an entity that is not one of the five predefined ones or a character.
    Entity,
    ProcessingInstruction,
    TooDeep,
    TooMany(&'static str),
    TooLong(&'static str),
    /// The root is not `<domain>`.
    NotADomain,
    /// A part the profile needs is not in the domain.
    Missing(&'static str),
    /// A value the profile cannot hold.
    Invalid(&'static str),
    /// A valid profile that libvirt has no XML for.
    Unsupported(&'static str),
    Spec(SpecError),
    /// The second check of the writer found something that must never be written.
    Forbidden(&'static str),
}

impl From<SpecError> for XmlError {
    fn from(error: SpecError) -> Self {
        Self::Spec(error)
    }
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("the XML is too large"),
            Self::NotUtf8 => f.write_str("the XML is not UTF-8"),
            Self::ControlCharacter => f.write_str("the XML has a control character"),
            Self::Malformed => f.write_str("the XML is not well formed"),
            Self::Doctype => f.write_str("a DOCTYPE is refused"),
            Self::Entity => f.write_str("an entity other than the predefined ones is refused"),
            Self::ProcessingInstruction => f.write_str("a processing instruction is refused"),
            Self::TooDeep => f.write_str("the XML is nested too deep"),
            Self::TooMany(what) => write!(f, "too many {what}"),
            Self::TooLong(what) => write!(f, "a {what} is too long"),
            Self::NotADomain => f.write_str("the root element is not a domain"),
            Self::Missing(what) => write!(f, "the domain has no {what}"),
            Self::Invalid(what) => write!(f, "the {what} cannot be held by a profile"),
            Self::Unsupported(what) => write!(f, "no libvirt XML for {what}"),
            Self::Spec(error) => write!(f, "{error}"),
            Self::Forbidden(what) => write!(f, "refused to write {what}"),
        }
    }
}

impl std::error::Error for XmlError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_says_its_reason_and_never_echoes_the_document() {
        let cases = [
            (XmlError::TooLarge, "the XML is too large"),
            (XmlError::NotUtf8, "the XML is not UTF-8"),
            (
                XmlError::ControlCharacter,
                "the XML has a control character",
            ),
            (XmlError::Malformed, "the XML is not well formed"),
            (XmlError::Doctype, "a DOCTYPE is refused"),
            (
                XmlError::Entity,
                "an entity other than the predefined ones is refused",
            ),
            (
                XmlError::ProcessingInstruction,
                "a processing instruction is refused",
            ),
            (XmlError::TooDeep, "the XML is nested too deep"),
            (XmlError::TooMany("elements"), "too many elements"),
            (XmlError::TooLong("name"), "a name is too long"),
            (XmlError::NotADomain, "the root element is not a domain"),
            (XmlError::Missing("name"), "the domain has no name"),
            (
                XmlError::Invalid("vcpu"),
                "the vcpu cannot be held by a profile",
            ),
            (
                XmlError::Unsupported("an nvme disk"),
                "no libvirt XML for an nvme disk",
            ),
            (XmlError::Forbidden("a hook"), "refused to write a hook"),
        ];
        for (error, text) in cases {
            assert_eq!(error.to_string(), text);
        }
        let spec = SpecError::Conflict("two things");
        assert_eq!(XmlError::from(spec.clone()).to_string(), spec.to_string());
    }
}
