//! Whether what is to be written fits in what the file system has left.

/// A block is the least that a file takes, and a folder is one: the room asked for is the bytes plus
/// this for each entry.
const SLACK_PER_ENTRY: u64 = 4096;

/// What the file system says it has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub bytes: u64,
    /// `None` when the file system does not say (some have no fixed number of inodes).
    pub inodes: Option<u64>,
}

impl Room {
    /// Room for `bytes` of content in `entries` entries, with a block of slack for each.
    pub fn fits(&self, bytes: u64, entries: u64) -> bool {
        let Some(wanted) = SLACK_PER_ENTRY
            .checked_mul(entries)
            .and_then(|slack| slack.checked_add(bytes))
        else {
            return false;
        };
        self.bytes >= wanted && self.inodes.is_none_or(|free| free >= entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_and_a_block_for_each_entry_must_be_there() {
        let room = Room {
            bytes: 10_000 + 3 * 4096,
            inodes: None,
        };
        assert!(room.fits(10_000, 3));
        assert!(!room.fits(10_001, 3));
        assert!(!room.fits(10_000, 4));
    }

    #[test]
    fn the_inodes_are_asked_for_only_when_the_file_system_counts_them() {
        let counted = |free| Room {
            bytes: u64::MAX,
            inodes: Some(free),
        };
        assert!(counted(5).fits(0, 5));
        assert!(!counted(4).fits(0, 5));
        assert!(
            Room {
                bytes: u64::MAX,
                inodes: None
            }
            .fits(0, 1_000_000)
        );
    }

    #[test]
    fn a_size_that_overflows_is_never_room() {
        let room = Room {
            bytes: u64::MAX,
            inodes: None,
        };
        assert!(!room.fits(u64::MAX, 1));
    }
}
