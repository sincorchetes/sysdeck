//! Whether the machine has the memory that a key derivation asks for, looked at before it starts:
//! a file inside the bounds of `header.rs` may still ask for more than a small machine has free.

use std::io::Read;

use crate::Error;

/// Most bytes of `/proc/meminfo` that are read.
const MAX_MEMINFO: u64 = 64 * 1024;

/// A derivation may take at most this part of what is free (one half): the rest is for the
/// system, the file and the entries.
const SHARE_DIVISOR: u64 = 2;

/// The KiB that the kernel says are available, or nothing if it cannot be told.
pub(super) fn available_kib() -> Option<u64> {
    let mut text = String::new();
    std::fs::File::open("/proc/meminfo")
        .ok()?
        .take(MAX_MEMINFO)
        .read_to_string(&mut text)
        .ok()?;
    parse(&text)
}

fn parse(meminfo: &str) -> Option<u64> {
    let line = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?;
    line.split_whitespace().next()?.parse().ok()
}

/// Refuses a derivation that needs more than half of the memory that is available. When the
/// memory cannot be told it is not refused: the bound of the header is still there.
pub(super) fn ensure(needed_kib: u64, available_kib: Option<u64>) -> Result<(), Error> {
    match available_kib {
        Some(free) if needed_kib > free / SHARE_DIVISOR => Err(Error::Malformed(format!(
            "the key derivation needs {} MiB and the machine has {} MiB free",
            needed_kib / 1024,
            free / 1024
        ))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_available_memory_is_read_from_its_line() {
        let text = "MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:    8000000 kB\nBuffers: 5 kB\n";
        assert_eq!(parse(text), Some(8_000_000));
        assert_eq!(parse("MemTotal: 1 kB\n"), None);
        assert_eq!(parse("MemAvailable: lots kB\n"), None);
        assert_eq!(parse("MemAvailable:\n"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn this_machine_tells_how_much_is_available() {
        assert!(available_kib().is_some_and(|kib| kib > 0));
    }

    #[test]
    fn a_derivation_may_take_half_of_what_is_free_and_not_more() {
        assert!(ensure(500, Some(1000)).is_ok());
        assert!(ensure(0, Some(0)).is_ok());
        assert!(ensure(1, Some(1)).is_err());
        let error = ensure(262_144, Some(300 * 1024)).unwrap_err();
        assert!(
            matches!(&error, Error::Malformed(why) if why.contains("256 MiB") && why.contains("300 MiB")),
            "{error:?}"
        );
        assert!(
            ensure(u64::MAX, None).is_ok(),
            "unknown memory is not a refusal"
        );
    }
}
