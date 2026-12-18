//! Free text: a description and the origin of an installation image.

use crate::error::SpecError;
use crate::limits::{MAX_DESCRIPTION, MAX_ORIGIN};
use serde::Deserialize;
use std::fmt;

/// Characters that never reach a screen or a journal: controls, bidi controls and zero-width ones.
pub(crate) fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

fn checked(text: &str, max: usize, field: &'static str) -> Result<(), SpecError> {
    if text.len() > max {
        return Err(SpecError::invalid(field, "too long"));
    }
    if text.chars().any(is_hidden) {
        return Err(SpecError::invalid(
            field,
            "control, bidi or zero-width character",
        ));
    }
    Ok(())
}

macro_rules! free_text {
    ($(#[$doc:meta])* $name:ident, $max:expr, $field:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            pub fn new(text: &str) -> Result<Self, SpecError> {
                checked(text, $max, $field)?;
                Ok(Self(text.to_owned()))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = SpecError;
            fn try_from(text: String) -> Result<Self, SpecError> {
                checked(&text, $max, $field)?;
                Ok(Self(text))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

free_text!(
    /// One line of at most 1 KiB.
    Description, MAX_DESCRIPTION, "description"
);
free_text!(
    /// Where the user got an installation image from, kept in the machine's metadata.
    Origin, MAX_ORIGIN, "origin"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_passes_and_the_limit_is_exact() {
        assert!(Description::new("Windows 11 development machine").is_ok());
        assert!(Description::new(&"a".repeat(MAX_DESCRIPTION)).is_ok());
        assert!(Description::new(&"a".repeat(MAX_DESCRIPTION + 1)).is_err());
        assert!(Origin::new(&"a".repeat(MAX_ORIGIN)).is_ok());
        assert!(Origin::new(&"a".repeat(MAX_ORIGIN + 1)).is_err());
        assert_eq!(Description::default().as_str(), "");
    }

    #[test]
    fn hidden_characters_are_refused() {
        for bad in [
            "a\nb",
            "a\0b",
            "a\x1b[31m",
            "a\u{202E}b",
            "a\u{200B}b",
            "a\u{FEFF}",
            "a\u{2066}",
        ] {
            assert!(Description::new(bad).is_err(), "{bad:?}");
            assert!(Origin::try_from(bad.to_owned()).is_err(), "{bad:?}");
        }
        assert!(Description::new("caf\u{e9} \u{65e5}\u{672c}").is_ok());
    }

    #[test]
    fn each_range_of_hidden_characters_is_covered_at_both_ends() {
        for c in [
            '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}', '\u{2060}', '\u{2064}', '\u{2066}',
            '\u{2069}',
        ] {
            assert!(is_hidden(c), "{c:?}");
        }
        for c in [
            '\u{200A}', '\u{2010}', '\u{2029}', '\u{202F}', '\u{205F}', '\u{2065}', '\u{206A}',
        ] {
            assert!(!is_hidden(c) || c.is_control(), "{c:?}");
        }
    }

    #[test]
    fn display_is_the_text() {
        assert_eq!(
            Origin::new("vendor page").unwrap().to_string(),
            "vendor page"
        );
        assert_eq!(Description::new("x").unwrap().to_string(), "x");
    }
}
