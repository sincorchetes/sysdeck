//! The one error of the crate. Messages never echo the text of the file: that text is untrusted.

use std::fmt;

/// Why a path was refused (the model of the storage guard; the filesystem part is a later crate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRefusal {
    /// Not absolute (or `~/`), has `.`, `..`, an empty part, a control character or is too long.
    Malformed,
    /// Not strictly inside one of the allowed folders.
    OutsideAllowList,
    /// `/`, `/home`, `/etc`, `/var`, `/root` or the home itself.
    ForbiddenRoot,
    /// Under `/dev`, `/proc` or `/sys`.
    DeviceTree,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecError {
    /// The file is bigger than the bound.
    TooLarge {
        max: usize,
    },
    NotUtf8,
    /// A control character other than tab and line breaks, or a NUL.
    ControlCharacter,
    /// The TOML parser said no; the message is sanitized and cut.
    Toml(String),
    /// `schema` is missing, not an integer or not 1.
    Schema,
    /// A date-time anywhere in the file.
    DateTime,
    /// Tables or arrays nested deeper than the bound.
    TooDeep {
        max: usize,
    },
    /// More items than the bound.
    TooMany {
        what: &'static str,
        max: usize,
    },
    /// A value that the type refuses.
    Invalid {
        field: &'static str,
        reason: &'static str,
    },
    /// Two parts of the profile that cannot be together.
    Conflict(&'static str),
    Path(PathRefusal),
}

impl SpecError {
    pub(crate) const fn invalid(field: &'static str, reason: &'static str) -> Self {
        Self::Invalid { field, reason }
    }
}

impl fmt::Display for PathRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Malformed => "malformed path",
            Self::OutsideAllowList => "outside the allowed folders",
            Self::ForbiddenRoot => "a folder that is never allowed",
            Self::DeviceTree => "inside /dev, /proc or /sys",
        })
    }
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { max } => write!(f, "the profile is larger than {max} bytes"),
            Self::NotUtf8 => f.write_str("the profile is not valid UTF-8"),
            Self::ControlCharacter => f.write_str("the profile has a control character"),
            Self::Toml(message) => write!(f, "invalid TOML: {message}"),
            Self::Schema => f.write_str("`schema = 1` is required; other versions are not known"),
            Self::DateTime => f.write_str("date-times are not allowed in a profile"),
            Self::TooDeep { max } => write!(f, "nested deeper than {max} levels"),
            Self::TooMany { what, max } => write!(f, "more than {max} {what}"),
            Self::Invalid { field, reason } => write!(f, "{field}: {reason}"),
            Self::Conflict(reason) => f.write_str(reason),
            Self::Path(refusal) => write!(f, "path refused: {refusal}"),
        }
    }
}

impl std::error::Error for SpecError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_say_what_is_wrong_without_echoing_input() {
        assert_eq!(
            SpecError::invalid("name", "too long").to_string(),
            "name: too long"
        );
        assert!(
            SpecError::TooMany {
                what: "disks",
                max: 32
            }
            .to_string()
            .contains("32 disks")
        );
        assert!(
            SpecError::Path(PathRefusal::ForbiddenRoot)
                .to_string()
                .contains("never")
        );
        assert!(SpecError::Schema.to_string().contains("schema = 1"));
        assert!(SpecError::TooLarge { max: 7 }.to_string().contains('7'));
        assert!(SpecError::TooDeep { max: 8 }.to_string().contains('8'));
        assert!(
            SpecError::Conflict("a with b")
                .to_string()
                .contains("a with b")
        );
        assert!(
            SpecError::Toml("x".into())
                .to_string()
                .contains("invalid TOML")
        );
    }

    #[test]
    fn each_path_refusal_has_its_own_words() {
        let all = [
            PathRefusal::Malformed,
            PathRefusal::OutsideAllowList,
            PathRefusal::ForbiddenRoot,
            PathRefusal::DeviceTree,
        ];
        let texts: Vec<_> = all.iter().map(ToString::to_string).collect();
        for (i, a) in texts.iter().enumerate() {
            assert!(texts.iter().skip(i + 1).all(|b| a != b));
        }
    }
}
