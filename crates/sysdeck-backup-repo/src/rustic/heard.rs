//! What the library says while it backs up. `rustic_core` does not fail when it cannot read a
//! file: it skips it, finishes with a snapshot and says so only in its log (`WARN`, or `ERROR`
//! for what it cannot recover). A backup that heard one of those is not a copy of the folder.
//!
//! The listener is one process-wide logger, installed the first time and counting every record
//! of a `rustic*` target at warning level or above. So that the count is a backup's own, every
//! operation on a repository takes the **turn** of the process (`Hold` does, see `guard.rs`):
//! one runs at a time in a process, which costs nothing to a service that runs one thing, and
//! stops a check that warns from failing a backup next to it. If another logger was installed
//! first, nothing could be heard and **the backup is refused**.

use crate::error::RepoError;
use std::sync::{
    Mutex, MutexGuard, OnceLock, PoisonError,
    atomic::{AtomicU32, Ordering},
};

static PROBLEMS: AtomicU32 = AtomicU32::new(0);
static TURN: Mutex<()> = Mutex::new(());
static INSTALLED: OnceLock<bool> = OnceLock::new();

struct Counter;

impl log::Log for Counter {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn && metadata.target().starts_with("rustic")
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let _ = PROBLEMS.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                Some(n.saturating_add(1))
            });
        }
    }

    fn flush(&self) {}
}

/// Waits for the operation that has the process, if there is one.
pub(super) fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts counting from zero. The caller holds the turn.
pub(super) fn listen() -> Result<(), RepoError> {
    if !*INSTALLED.get_or_init(|| log::set_logger(&Counter).is_ok()) {
        return Err(RepoError::Internal);
    }
    // Anyone may have lowered the level since: what is not emitted is not heard.
    if log::max_level() < log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
    PROBLEMS.store(0, Ordering::Relaxed);
    Ok(())
}

pub(super) fn problems() -> u32 {
    PROBLEMS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_warning_of_the_library_is_counted() {
        let _turn = turn();
        listen().unwrap();
        assert_eq!(problems(), 0);
        log::warn!(target: "jiff::tz::timezone", "no time zone");
        log::error!(target: "other_crate", "not ours");
        log::info!(target: "rustic_core::x", "below the level");
        assert_eq!(problems(), 0);
        log::warn!(target: "rustic_core::progress", "error: scan /x");
        assert_eq!(problems(), 1);
        log::error!(target: "rustic_backend::local", "worse");
        assert_eq!(problems(), 2);
        listen().unwrap();
        assert_eq!(problems(), 0, "each backup starts from zero");
    }
}
