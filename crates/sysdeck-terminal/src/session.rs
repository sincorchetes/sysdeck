//! What the panel needs from a pseudo-terminal, as traits, so the panel never touches a
//! real one in its tests and the one place that spawns a process can be replaced.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The largest terminal the panel will ask for. A terminal's memory grows with
/// `rows * cols` (and with the scrollback on top of it), so a huge window cannot be
/// used to make sysdeck allocate without bound; what does not fit is simply not drawn.
pub const MAX_ROWS: u16 = 200;
pub const MAX_COLS: u16 = 400;

/// Size of the terminal in cells, always between 1 and the limits above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Size {
    pub const DEFAULT: Self = Self { rows: 24, cols: 80 };

    pub fn clamped(rows: u16, cols: u16) -> Self {
        Self {
            rows: rows.clamp(1, MAX_ROWS),
            cols: cols.clamp(1, MAX_COLS),
        }
    }
}

/// The writing side of a running terminal program.
pub trait Session {
    /// Sends bytes to the program, as if typed.
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()>;

    /// Tells the program the window changed size.
    fn resize(&mut self, size: Size) -> io::Result<()>;

    /// The folder the program is in, if it can be known: a new tab or split starts there.
    fn directory(&self) -> Option<PathBuf> {
        None
    }

    /// A short name for what is running, for the tab: the program in the foreground, or the
    /// folder when it is the shell itself. Free of control characters and bounded.
    fn title(&self) -> Option<String> {
        None
    }
}

/// A started program: where to write to it and where its output comes from.
pub struct Spawned {
    pub session: Box<dyn Session>,
    pub output: Box<dyn Read + Send>,
}

/// Starts the program the panel shows, in a folder if one is given.
pub trait Spawner {
    fn spawn(&self, size: Size, directory: Option<&Path>) -> io::Result<Spawned>;

    /// Hands a web address (already checked by `link::is_openable`) to the program that opens
    /// them. It is the only other thing that starts a process, so it lives here.
    fn open_link(&self, _url: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_never_empty_or_above_the_limits() {
        assert_eq!(Size::clamped(0, 0), Size { rows: 1, cols: 1 });
        let huge = Size::clamped(u16::MAX, u16::MAX);
        assert_eq!(
            huge,
            Size {
                rows: MAX_ROWS,
                cols: MAX_COLS
            }
        );
        assert_eq!(
            Size::clamped(30, 100),
            Size {
                rows: 30,
                cols: 100
            }
        );
    }
}
