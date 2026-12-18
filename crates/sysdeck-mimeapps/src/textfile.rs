use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use crate::error::Error;

/// The text of a regular file, `None` if there is no such file. Over `max` bytes, with a NUL
/// byte or not UTF-8 is an error, before more than `max + 1` bytes are held.
pub(crate) fn read_text(path: &Path, max: usize) -> Result<Option<String>, Error> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !meta.is_file() {
        return Err(Error::Malformed);
    }
    if meta.len() > max as u64 {
        return Err(Error::TooBig);
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(Error::TooBig);
    }
    if bytes.contains(&0) {
        return Err(Error::Malformed);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| Error::Malformed)
}

/// Like [`read_text`] for the files of the system: whatever is wrong with one, it is not there.
pub(crate) fn read_text_lenient(path: &Path, max: usize) -> Option<String> {
    read_text(path, max).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    #[test]
    fn reads_text_and_missing_is_none() {
        let dir = TestDir::new();
        let file = dir.write("a", "hello");
        assert_eq!(read_text(&file, 5).unwrap().as_deref(), Some("hello"));
        assert!(read_text(&dir.path().join("none"), 5).unwrap().is_none());
    }

    #[test]
    fn an_error_that_is_not_a_missing_file_is_an_error() {
        let dir = TestDir::new();
        let file = dir.write("a", "x");
        let result = read_text(&file.join("child"), 10);
        assert!(matches!(result, Err(Error::Io(_))));
    }

    #[test]
    fn the_read_is_bounded_even_when_the_size_says_zero() {
        let maps = Path::new("/proc/self/maps");
        assert!(matches!(read_text(maps, 10), Err(Error::TooBig)));
    }

    #[test]
    fn refuses_what_is_over_the_bound_has_nul_or_is_not_utf8() {
        let dir = TestDir::new();
        let file = dir.write("a", "hello!");
        assert!(matches!(read_text(&file, 5), Err(Error::TooBig)));
        let nul = dir.write_bytes("b", b"a\0b");
        assert!(matches!(read_text(&nul, 10), Err(Error::Malformed)));
        let latin = dir.write_bytes("c", &[0xff, 0xfe]);
        assert!(matches!(read_text(&latin, 10), Err(Error::Malformed)));
        assert!(matches!(read_text(dir.path(), 10), Err(Error::Malformed)));
        assert!(read_text_lenient(&nul, 10).is_none());
        assert!(read_text_lenient(&file, 6).is_some());
    }
}
