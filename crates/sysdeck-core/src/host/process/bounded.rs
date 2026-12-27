//! The files of `/proc` read with a bound. A process chooses how long its command line is, and
//! any user chooses how many processes there are: what is listed for a privileged service is
//! bounded before it is kept.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

/// The most that is read of `stat`, `io`, `cmdline` or `cgroup` of a process. A command line
/// longer than this is shown cut.
pub const MOST_SMALL: u64 = 4096;
/// The most that is read of `status` of a process, which has a line for each set of CPUs.
pub const MOST_STATUS: u64 = 65_536;
/// The most that is read of the `stat` of the machine, which has a line for each CPU and one
/// with every interrupt.
pub const MOST_MACHINE: u64 = 1_048_576;
/// The most processes that are listed; the ones after it are left out.
pub const MOST_PROCESSES: usize = 65_536;

/// The first `most` bytes of the file, as text. What is not UTF-8 (a command line may be
/// anything, and a cut may fall inside a character) is shown as the replacement character.
pub fn read(path: &Path, most: u64) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?.take(most).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::TempDir;

    use super::*;

    #[test]
    fn a_file_longer_than_the_bound_is_cut_at_it() {
        let dir = TempDir::new("core-bounded");
        let path = dir.path().join("cmdline");
        std::fs::write(&path, "a".repeat(10_000)).unwrap();
        assert_eq!(read(&path, 4096).unwrap().len(), 4096);
        assert_eq!(read(&path, 4095).unwrap().len(), 4095);
    }

    #[test]
    fn a_short_file_is_read_whole_and_a_missing_one_is_an_error() {
        let dir = TempDir::new("core-bounded");
        let path = dir.path().join("io");
        std::fs::write(&path, "read_bytes: 1\n").unwrap();
        assert_eq!(read(&path, 4096).unwrap(), "read_bytes: 1\n");
        assert!(read(&dir.path().join("gone"), 4096).is_err());
    }

    #[test]
    fn bytes_that_are_not_text_do_not_lose_the_rest() {
        let dir = TempDir::new("core-bounded");
        let path = dir.path().join("cmdline");
        std::fs::write(&path, b"ok\xff\0arg").unwrap();
        assert_eq!(read(&path, 4096).unwrap(), "ok\u{fffd}\0arg");
    }
}
