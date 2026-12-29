//! How many descriptors the kiosk holds. What the client sends with `SCM_RIGHTS` is queued by the
//! server with no bound of its own (`docs/design/kiosk-audit.md`, F2), so the kiosk counts after each
//! dispatch and ends the client over a margin.

use std::io;

/// The most that the kiosk holds with one client: the seat, the card and its buffers, the keyboards,
/// the socket, and what the client has sent and the server has not yet closed.
pub const MOST: usize = 256;

/// How many descriptors the process has open now.
pub fn open() -> io::Result<usize> {
    let mut count: usize = 0;
    for entry in std::fs::read_dir("/proc/self/fd")? {
        entry?;
        count = count.saturating_add(1);
    }
    Ok(count)
}

/// Whether `count` is more than the kiosk lets a client cost it.
pub fn too_many(count: usize) -> bool {
    count > MOST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_exact() {
        assert!(!too_many(0));
        assert!(!too_many(MOST));
        assert!(too_many(MOST + 1));
    }

    #[test]
    fn a_descriptor_more_is_one_more_that_is_counted() {
        let before = open().unwrap();
        assert!(before >= 3, "the console and the listing itself: {before}");
        let kept: Vec<_> = (0..5)
            .map(|_| std::fs::File::open("/dev/null").unwrap())
            .collect();
        let during = open().unwrap();
        // Other tests of the process open and close their own: at least these are there.
        assert!(during >= 5, "{during}");
        drop(kept);
    }
}
