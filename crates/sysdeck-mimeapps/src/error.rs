use std::{fmt, io};

/// Why a file could not be read or written, or an operation refused.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// A file or a line over its bound.
    TooBig,
    /// More entries or ids than allowed.
    TooMany,
    /// Not text, or text with a NUL byte.
    Malformed,
    /// A MIME type or a desktop file id that is not valid, so it is never written.
    Invalid(&'static str),
    /// The file is not what was loaded: someone else wrote it meanwhile.
    Changed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::TooBig => f.write_str("file too big"),
            Self::TooMany => f.write_str("too many entries"),
            Self::Malformed => f.write_str("file is not valid text"),
            Self::Invalid(what) => write!(f, "invalid {what}"),
            Self::Changed => f.write_str("file changed since it was loaded"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    #[test]
    fn says_what_went_wrong() {
        let io = Error::Io(io::Error::from(io::ErrorKind::NotFound));
        assert!(!io.to_string().is_empty());
        assert_eq!(Error::TooBig.to_string(), "file too big");
        assert_eq!(Error::TooMany.to_string(), "too many entries");
        assert_eq!(Error::Malformed.to_string(), "file is not valid text");
        assert_eq!(Error::Invalid("MIME type").to_string(), "invalid MIME type");
        assert_eq!(
            Error::Changed.to_string(),
            "file changed since it was loaded"
        );
    }

    #[test]
    fn only_io_has_a_source() {
        let io = Error::from(io::Error::from(io::ErrorKind::NotFound));
        assert!(io.source().is_some());
        assert!(Error::TooBig.source().is_none());
        assert!(Error::Changed.source().is_none());
    }
}
