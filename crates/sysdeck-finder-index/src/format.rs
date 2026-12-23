//! The bytes of an index, version 1, little endian:
//!
//! ```text
//! magic      8   "SDFINDIX"
//! version    2   1
//! flags      2   bit 0: the pass was cut short (partial); the others must be 0
//! scanned_at 8   seconds of the clock since 1970
//! skipped    4   directories and names that the pass could not take
//! count      4   how many entries follow
//! entries        count times: kind (1), length of the path (2), the path (length bytes)
//! ```
//!
//! Everything is checked before it is used, and the memory that is asked for is never more than
//! the bytes that are there can fill: a header that says four billion entries over ten bytes is an
//! error and not an allocation.

use crate::error::Error;
use crate::model::{Entry, Index, Kind};
use crate::paths::{MAX_PATH_BYTES, is_valid_path};

const MAGIC: [u8; 8] = *b"SDFINDIX";
const VERSION: u16 = 1;
const PARTIAL: u16 = 1;
const HEADER_BYTES: usize = 28;
/// What an entry takes at least: its kind, its length, and one byte of path.
const SMALLEST_ENTRY: usize = 4;
/// What each entry takes besides its path.
const ENTRY_OVERHEAD: usize = 3;

/// The most entries that an index holds.
pub const MAX_ENTRIES: usize = 2_000_000;
/// The most bytes that an index takes: more is not read, and not written.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

/// Whether `index` is one that can be read back (not too many entries, only paths that are valid,
/// and not more than [`MAX_FILE_BYTES`]), and how many bytes it takes if so. Nothing is made of it:
/// it is what is looked at before anything is written.
pub(crate) fn check(index: &Index) -> Result<usize, Error> {
    if !within_entry_limit(index.entries.len()) {
        return Err(Error::TooManyEntries);
    }
    if let Some(at) = index
        .entries
        .iter()
        .position(|entry| !is_valid_path(&entry.path))
    {
        return Err(Error::BadPath { at });
    }
    let total = encoded_size(index);
    if !u64::try_from(total).is_ok_and(fits_in_file) {
        return Err(Error::TooBig);
    }
    Ok(total)
}

/// The bytes of `index`, if it is one that can be read back (see [`check`]).
pub fn encode(index: &Index) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::with_capacity(check(index)?);
    write_to(index, &mut bytes)?;
    Ok(bytes)
}

/// Writes the bytes of an index that [`check`] accepted, one entry after another, so that what is
/// held is the index and not the index and a copy of its bytes: a pass over a home of a million and a
/// half of names would otherwise hold 150 MiB more only to write them.
pub(crate) fn write_to(index: &Index, out: &mut impl std::io::Write) -> Result<(), Error> {
    let count = u32::try_from(index.entries.len()).map_err(|_| Error::TooManyEntries)?;
    out.write_all(&MAGIC)?;
    out.write_all(&VERSION.to_le_bytes())?;
    out.write_all(&(if index.partial { PARTIAL } else { 0 }).to_le_bytes())?;
    out.write_all(&index.scanned_at.to_le_bytes())?;
    out.write_all(&index.skipped.to_le_bytes())?;
    out.write_all(&count.to_le_bytes())?;
    for entry in &index.entries {
        // A path of at most 4096 bytes fits in two.
        let length = u16::try_from(entry.path.len()).map_err(|_| Error::TooBig)?;
        out.write_all(&[entry.kind.byte()])?;
        out.write_all(&length.to_le_bytes())?;
        out.write_all(entry.path.as_bytes())?;
    }
    Ok(())
}

/// The index that `bytes` are, if they are one: every way in which they are not is an error.
pub fn decode(bytes: &[u8]) -> Result<Index, Error> {
    if !u64::try_from(bytes.len()).is_ok_and(fits_in_file) {
        return Err(Error::TooBig);
    }
    let mut cursor = Cursor { bytes, at: 0 };
    if cursor.take(MAGIC.len())? != MAGIC {
        return Err(Error::BadMagic);
    }
    let version = cursor.u16()?;
    if version != VERSION {
        return Err(Error::UnknownVersion(version));
    }
    let flags = cursor.u16()?;
    if flags & !PARTIAL != 0 {
        return Err(Error::BadFlags);
    }
    let scanned_at = cursor.u64()?;
    let skipped = cursor.u32()?;
    let count = usize::try_from(cursor.u32()?).map_err(|_| Error::TooManyEntries)?;
    if !within_entry_limit(count) {
        return Err(Error::TooManyEntries);
    }
    // No more room is made than the bytes that are left could fill.
    let room = room_for(count, cursor.left());
    let mut entries = Vec::with_capacity(room);
    for at in 0..count {
        entries.push(cursor.entry(at)?);
    }
    if cursor.left() != 0 {
        return Err(Error::TrailingBytes);
    }
    Ok(Index {
        scanned_at,
        partial: flags & PARTIAL != 0,
        skipped,
        entries,
    })
}

/// How many bytes `index` takes once encoded.
fn encoded_size(index: &Index) -> usize {
    index
        .entries
        .iter()
        .map(|entry| ENTRY_OVERHEAD + entry.path.len())
        .sum::<usize>()
        + HEADER_BYTES
}

fn within_entry_limit(count: usize) -> bool {
    count <= MAX_ENTRIES
}

/// Whether a file or an index of this many bytes is within [`MAX_FILE_BYTES`].
pub(crate) fn fits_in_file(bytes: u64) -> bool {
    bytes <= MAX_FILE_BYTES
}

/// How much room is made for `count` entries when `left` bytes remain: no more than those bytes
/// could fill, however many the header says.
fn room_for(count: usize, left: usize) -> usize {
    count.min(left / SMALLEST_ENTRY)
}

/// Reads the bytes in order, and says `Truncated` where they end.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(length).ok_or(Error::Truncated)?;
        let taken = self.bytes.get(self.at..end).ok_or(Error::Truncated)?;
        self.at = end;
        Ok(taken)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let bytes = <[u8; 2]>::try_from(self.take(2)?).map_err(|_| Error::Truncated)?;
        Ok(u16::from_le_bytes(bytes))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let bytes = <[u8; 4]>::try_from(self.take(4)?).map_err(|_| Error::Truncated)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Result<u64, Error> {
        let bytes = <[u8; 8]>::try_from(self.take(8)?).map_err(|_| Error::Truncated)?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// The entry number `at`.
    fn entry(&mut self, at: usize) -> Result<Entry, Error> {
        let byte = self.take(1)?.first().copied().ok_or(Error::Truncated)?;
        let kind = Kind::from_byte(byte).ok_or(Error::BadKind { at })?;
        let length = usize::from(self.u16()?);
        if length > MAX_PATH_BYTES {
            return Err(Error::BadPath { at });
        }
        let path = std::str::from_utf8(self.take(length)?).map_err(|_| Error::BadPath { at })?;
        if !is_valid_path(path) {
            return Err(Error::BadPath { at });
        }
        Ok(Entry {
            kind,
            path: path.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests;
