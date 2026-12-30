//! The files of `/proc` read with a bound. A process chooses how long its command line is, and
//! any user chooses how many processes there are: what is listed for a privileged service is
//! bounded before it is kept.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

/// The most that is read of `stat` or `io` of a process.
pub const MOST_SMALL: u64 = 4096;
/// The most that is read of `cmdline` or `cgroup` of a process, which its owner chooses. A
/// command line longer than this is shown cut.
pub const MOST_TEXT: u64 = 1024;
/// The most bytes of those texts (command lines, cgroups and units) that one list holds: a user
/// who starts many processes with long command lines cannot make the list of the machine pass
/// what one message of D-Bus carries, nor make the service keep hundreds of megabytes. The
/// processes after it are listed by their name alone.
pub const MOST_LISTED_TEXT: usize = 16 * 1024 * 1024;
/// The most that is read of `status` of a process, which has a line for each set of CPUs.
pub const MOST_STATUS: u64 = 65_536;
/// The most that is read of the `stat` of the machine, which has a line for each CPU and one
/// with every interrupt.
pub const MOST_MACHINE: u64 = 1_048_576;
/// The most processes that are listed; the ones after it are left out.
pub const MOST_PROCESSES: usize = 65_536;

/// The first `most` bytes of the file, as text of at most `most` bytes. What is not UTF-8 (a
/// command line may be anything, and a cut may fall inside a character) is shown as `?`, one
/// byte: the replacement character would make each such byte three.
pub fn read(path: &Path, most: u64) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?.take(most).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).replace(char::REPLACEMENT_CHARACTER, "?"))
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
        assert_eq!(read(&path, 4096).unwrap(), "ok?\0arg");
    }

    #[test]
    fn bytes_that_are_not_text_take_no_more_room_than_they_had() {
        let dir = TempDir::new("core-bounded");
        let path = dir.path().join("cmdline");
        std::fs::write(&path, [0xff_u8; 64]).unwrap();
        assert_eq!(read(&path, 4096).unwrap(), "?".repeat(64));
    }
}
