//! The side channel through which `sysdeck-wm` gives the pixels of a picture to the program
//! that asked for it, when that program cannot read the buffer of the card itself: on NVIDIA
//! the buffers the card draws into are tiled and cannot be mapped (`docs/design/screencast.md`,
//! "Buffers of the card"). The channel is one socket the compositor hands to the portal when it
//! starts it, so no other program can reach it.
//!
//! Only the format of the messages is here, with its bounds: everything that comes through is
//! checked before anything is allocated, and a malformed message is an error, never a panic.
//!
//! A program says which of its buffers it wants the pixels of (`Command`); for each picture the
//! compositor drew into one of them it sends a `Header` and then `Header::byte_count` bytes.

#![forbid(unsafe_code)]

use std::fmt;
use std::io::{self, Read, Write};

/// Opens every message, so a stream that is out of step is noticed.
const MAGIC: [u8; 4] = *b"SDPX";

/// The longest side of a picture, as the capture accepts (`sysdeck-capture`).
pub const MOST_SIDE: u32 = 16_384;

/// The most bytes of one picture: 8K at four bytes a pixel, with room to spare.
pub const MOST_BYTES: usize = 256 * 1024 * 1024;

/// Bytes of a command: the magic, what to do and the buffer.
pub const COMMAND_LEN: usize = 9;

/// Bytes of a header: the magic and five numbers.
pub const HEADER_LEN: usize = 24;

const WANT: u8 = 1;
const DROP: u8 = 2;

/// What the program asks of the compositor. The buffer is the number of its `wl_buffer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Give the pixels of each picture drawn into this buffer.
    Want(u32),
    /// Stop giving them.
    Drop(u32),
}

/// What comes before the pixels of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub buffer: u32,
    pub width: u32,
    pub height: u32,
    /// The `fourcc` code of the pixels, four bytes each.
    pub format: u32,
    /// Bytes of each row: the rows are tight, `width` times four.
    pub stride: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    OutOfStep,
    UnknownCommand,
    BadSize,
}

impl fmt::Display for Fault {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::OutOfStep => "the channel of pixels is out of step",
            Self::UnknownCommand => "the channel of pixels said something unknown",
            Self::BadSize => "the channel of pixels gave a size that cannot be right",
        })
    }
}

impl std::error::Error for Fault {}

fn invalid(fault: Fault) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, fault)
}

impl Command {
    pub fn to_bytes(self) -> [u8; COMMAND_LEN] {
        let (kind, buffer) = match self {
            Self::Want(buffer) => (WANT, buffer),
            Self::Drop(buffer) => (DROP, buffer),
        };
        let mut bytes = [0; COMMAND_LEN];
        bytes[..4].copy_from_slice(&MAGIC);
        bytes[4] = kind;
        bytes[5..].copy_from_slice(&buffer.to_le_bytes());
        bytes
    }

    pub fn parse(bytes: &[u8; COMMAND_LEN]) -> Result<Self, Fault> {
        if bytes[..4] != MAGIC {
            return Err(Fault::OutOfStep);
        }
        let buffer = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]);
        match bytes[4] {
            WANT => Ok(Self::Want(buffer)),
            DROP => Ok(Self::Drop(buffer)),
            _ => Err(Fault::UnknownCommand),
        }
    }
}

impl Header {
    /// How many bytes of pixels follow.
    pub fn byte_count(&self) -> usize {
        // Checked by `parse` and `new`: both sides are bounded, so this cannot overflow.
        (self.stride as usize).saturating_mul(self.height as usize)
    }

    /// A header for rows that are tight. `None` if the size cannot be right.
    pub fn new(buffer: u32, (width, height): (u32, u32), format: u32) -> Option<Self> {
        let header = Self {
            buffer,
            width,
            height,
            format,
            stride: width.checked_mul(4)?,
        };
        header.is_sane().then_some(header)
    }

    fn is_sane(&self) -> bool {
        let sides = 1..=MOST_SIDE;
        sides.contains(&self.width)
            && sides.contains(&self.height)
            && self.width.checked_mul(4) == Some(self.stride)
            && self.byte_count() <= MOST_BYTES
    }

    pub fn to_bytes(self) -> [u8; HEADER_LEN] {
        let mut bytes = [0; HEADER_LEN];
        bytes[..4].copy_from_slice(&MAGIC);
        let numbers = [
            self.buffer,
            self.width,
            self.height,
            self.format,
            self.stride,
        ];
        for (at, number) in numbers.iter().enumerate() {
            let from = 4 + at * 4;
            bytes[from..from + 4].copy_from_slice(&number.to_le_bytes());
        }
        bytes
    }

    pub fn parse(bytes: &[u8; HEADER_LEN]) -> Result<Self, Fault> {
        if bytes[..4] != MAGIC {
            return Err(Fault::OutOfStep);
        }
        let number = |at: usize| {
            let from = 4 + at * 4;
            u32::from_le_bytes([
                bytes[from],
                bytes[from + 1],
                bytes[from + 2],
                bytes[from + 3],
            ])
        };
        let header = Self {
            buffer: number(0),
            width: number(1),
            height: number(2),
            format: number(3),
            stride: number(4),
        };
        header.is_sane().then_some(header).ok_or(Fault::BadSize)
    }
}

/// The next command, or `None` if the other side closed the channel before it began.
pub fn read_command(from: &mut impl Read) -> io::Result<Option<Command>> {
    let mut bytes = [0; COMMAND_LEN];
    if !fill(from, &mut bytes)? {
        return Ok(None);
    }
    Command::parse(&bytes).map(Some).map_err(invalid)
}

/// The next header and the pixels after it, or `None` if the channel closed before it began.
pub fn read_picture(from: &mut impl Read) -> io::Result<Option<(Header, Vec<u8>)>> {
    let mut bytes = [0; HEADER_LEN];
    if !fill(from, &mut bytes)? {
        return Ok(None);
    }
    let header = Header::parse(&bytes).map_err(invalid)?;
    let mut pixels = vec![0; header.byte_count()];
    from.read_exact(&mut pixels)?;
    Ok(Some((header, pixels)))
}

/// A header and its pixels, as one message. `pixels` must be as long as the header says.
pub fn write_picture(to: &mut impl Write, header: &Header, pixels: &[u8]) -> io::Result<()> {
    if pixels.len() != header.byte_count() || !header.is_sane() {
        return Err(invalid(Fault::BadSize));
    }
    to.write_all(&header.to_bytes())?;
    to.write_all(pixels)
}

/// Fills `bytes`; false if the stream ended before the first of them.
fn fill(from: &mut impl Read, bytes: &mut [u8]) -> io::Result<bool> {
    let mut have = 0;
    while have < bytes.len() {
        match from.read(&mut bytes[have..]) {
            Ok(0) if have == 0 => return Ok(false),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(count) => have += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
