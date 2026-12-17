//! The one member of the zip that is read, `export.data`, in wiped memory and within bounds.

use std::io::{Cursor, Read};

use zeroize::Zeroizing;
use zip::{ZipArchive, result::ZipError};

use crate::{Error, MAX_FILE};

const MEMBER: &str = "export.data";
const MAGIC: &[u8] = b"PK\x03\x04";
/// A `.1pux` has a handful of members (the data, the icons and the attachments are files of their
/// own); more than this is not one.
pub(super) const MAX_MEMBERS: usize = 64;
/// What the JSON may be once uncompressed: what a file may be.
pub(super) const MAX_UNCOMPRESSED: u64 = MAX_FILE as u64;

fn open(bytes: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, ZipError> {
    ZipArchive::new(Cursor::new(bytes))
}

fn malformed(error: &ZipError) -> Error {
    Error::Malformed(format!("zip: {error}"))
}

/// Whether the bytes are a zip that has `export.data`: the beginning and the list of members, with
/// nothing read of any of them.
pub(crate) fn looks_like(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_FILE
        && bytes.starts_with(MAGIC)
        && open(bytes).is_ok_and(|archive| archive.index_for_name(MEMBER).is_some())
}

/// The bytes of `export.data`, no more than [`MAX_UNCOMPRESSED`] of them: the size it declares is
/// checked first, and what is read is held to it, so a header that lies cannot grow the memory.
pub(super) fn export_data(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    if !bytes.starts_with(MAGIC) {
        return Err(Error::NotRecognised);
    }
    let mut archive = open(bytes).map_err(|e| malformed(&e))?;
    if archive.len() > MAX_MEMBERS {
        return Err(Error::Malformed(format!(
            "zip: {} members, at most {MAX_MEMBERS}",
            archive.len()
        )));
    }
    let mut file = match archive.by_name(MEMBER) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Err(Error::NotRecognised),
        Err(e) => return Err(malformed(&e)),
    };
    let declared = file.size();
    if declared > MAX_UNCOMPRESSED {
        return Err(Error::Malformed(format!(
            "zip: {MEMBER} is {declared} bytes, at most {MAX_UNCOMPRESSED}"
        )));
    }
    let mut json = Zeroizing::new(Vec::with_capacity(usize::try_from(declared).unwrap_or(0)));
    let read_error = |e: std::io::Error| Error::Malformed(format!("zip: {MEMBER}: {e}"));
    (&mut file)
        .take(declared)
        .read_to_end(&mut json)
        .map_err(read_error)?;
    // Asking for one byte more makes the zip reader check the size and the CRC it declares, which
    // `take` alone would never reach: a header that lies is an error, not a shorter text.
    if file.read(&mut [0_u8; 1]).map_err(read_error)? > 0 {
        return Err(Error::Malformed(format!(
            "zip: {MEMBER} is longer than it says"
        )));
    }
    Ok(json)
}
