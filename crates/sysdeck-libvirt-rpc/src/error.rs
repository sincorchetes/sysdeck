use std::{fmt, io};

/// Everything that can go wrong in the codec. A hostile peer gets one of these, never a panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The data ends before the value does.
    Truncated,
    /// The peer closed the connection before it began a packet.
    Closed,
    /// A length or a count is above what the caller allows.
    TooLong {
        what: &'static str,
        len: u64,
        max: u64,
    },
    BadBool(u32),
    /// The bytes that pad a value to a multiple of four are not zero.
    BadPadding,
    BadUtf8,
    /// A string of libvirt cannot hold a NUL.
    EmbeddedNul,
    TrailingBytes(usize),
    PacketTooShort(u32),
    PacketTooLarge(u32),
    UnknownKind(i32),
    UnknownStatus(i32),
    /// The type of a typed parameter is not one of libvirt's seven.
    UnknownType(i32),
    /// Calls that pass file descriptors are not part of the subset.
    FileDescriptors,
    /// A count that cannot be below zero is.
    Negative {
        what: &'static str,
    },
    Io(io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "the data ends too soon"),
            Self::Closed => write!(f, "the peer closed the connection"),
            Self::TooLong { what, len, max } => write!(f, "{what} of {len} is above {max}"),
            Self::BadBool(word) => write!(f, "{word} is not a boolean"),
            Self::BadPadding => write!(f, "the padding is not zero"),
            Self::BadUtf8 => write!(f, "a string is not UTF-8"),
            Self::EmbeddedNul => write!(f, "a string holds a NUL"),
            Self::TrailingBytes(count) => write!(f, "{count} bytes follow the value"),
            Self::PacketTooShort(len) => write!(f, "a packet of {len} bytes has no header"),
            Self::PacketTooLarge(len) => write!(f, "a packet of {len} bytes is too large"),
            Self::UnknownKind(kind) => write!(f, "packet type {kind} is unknown"),
            Self::UnknownStatus(status) => write!(f, "packet status {status} is unknown"),
            Self::UnknownType(kind) => write!(f, "parameter type {kind} is unknown"),
            Self::FileDescriptors => write!(f, "file descriptors are not supported"),
            Self::Negative { what } => write!(f, "{what} is below zero"),
            Self::Io(kind) => write!(f, "the socket failed: {kind}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            Self::Truncated
        } else {
            Self::Io(error.kind())
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
