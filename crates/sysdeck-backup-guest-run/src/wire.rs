//! What the server needs of a connection, with no socket in it: so that what it does with a slow, silent
//! or hostile client is tried without waiting for one. The real connection is in [`crate::socket`].

/// What was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A line, without its `\n`.
    Text(String),
    /// The other side closed: before the line was whole, or with nothing said.
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// The time ran out before the line was whole (or before the reply was written).
    Timeout,
    /// More than [`crate::MAX_LINE`] bytes and no end of line.
    TooLong,
    /// A line that is not text.
    NotText,
    Io,
}

/// One connection, already accepted.
pub trait Wire {
    /// The user at the other end, as the kernel says it (`SO_PEERCRED`), if it can be told.
    fn peer_uid(&self) -> Option<u32>;

    /// One line, with a **total** time of `within_ms` to get it whole: a client that sends a byte at a
    /// time does not get more time with each byte.
    fn read_line(&mut self, within_ms: u64) -> Result<Line, WireError>;

    /// Whether something is waiting to be read right now (an end of file counts).
    fn pending(&mut self) -> bool;

    /// One line and its `\n`, in `within_ms` at the most.
    fn write_line(&mut self, text: &str, within_ms: u64) -> Result<(), WireError>;
}
