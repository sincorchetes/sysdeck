//! One pass: the home is walked, and the index is written whole in the folder of the program.

use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_finder_index::{Error, Filesystem, scan, write_atomic};

use crate::plan::Plan;

/// What a pass found, for the line of the journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub entries: usize,
    pub skipped: u32,
    pub partial: bool,
}

impl Summary {
    /// One line: how many names, how many could not be taken, and whether a bound was reached.
    pub fn line(&self, took: Duration) -> String {
        let partial = if self.partial {
            ", cut short by a bound"
        } else {
            ""
        };
        format!(
            "{} names, {} skipped{partial}, in {:.2} s",
            self.entries,
            self.skipped,
            took.as_secs_f64()
        )
    }
}

/// The folder of the index, made if it is not there and only the user's (`0700`). It has to be there
/// before the program confines itself: Landlock is given a folder that exists.
pub fn prepare_folder(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

/// The seconds of the clock since 1970; a clock that says before it is taken for 0.
pub fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Walks `plan.home` on `fs` and writes the index in `plan.folder`, as made at `now`.
pub fn pass(fs: &impl Filesystem, plan: &Plan, now: u64) -> Result<Summary, Error> {
    let index = scan(fs, &plan.home, now)?;
    write_atomic(&plan.folder, &index)?;
    Ok(Summary {
        entries: index.entries.len(),
        skipped: index.skipped,
        partial: index.partial,
    })
}

#[cfg(test)]
mod tests;
