//! How a profile reaches the kernel. The D-Bus service only knows this trait, so the kernel
//! can be replaced by a fake in the tests.

use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use sysdeck_core::{
    battery_charge::{self, Mode},
    power_profile::{
        Profile, Refusal, Setting, plan,
        sysfs::{Target, available, supply, targets},
    },
    power_saving::{self, Saving},
};

/// Most failures told by name; the rest are only counted.
const MAX_TOLD: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// The profile does not apply here, and why.
    Refused(Refusal),
    /// Some of what it sets could not be written (usually: the udev rule is not in place).
    Failed(String),
}

pub trait Applier {
    /// Applies `profile`; how many files were written is the answer.
    fn apply(&self, profile: Profile) -> Result<usize, ApplyError>;

    /// Switches a saving on or off; how many files were written is the answer.
    fn set_saving(&self, saving: Saving, on: bool) -> Result<usize, ApplyError>;

    /// Chooses how the battery is charged; how many files were written is the answer.
    fn set_charge(&self, mode: Mode) -> Result<usize, ApplyError>;
}

/// The kernel, through `/sys` (or a tree laid out like it).
pub struct Kernel {
    root: PathBuf,
}

impl Default for Kernel {
    fn default() -> Self {
        Self::at("/sys".into())
    }
}

impl Kernel {
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }
}

impl Applier for Kernel {
    fn apply(&self, profile: Profile) -> Result<usize, ApplyError> {
        let writes = plan(profile, supply(&self.root), &available(&self.root))
            .map_err(ApplyError::Refused)?;
        let (mut done, mut failed) = (0_usize, vec![]);
        for write in &writes {
            for target in targets(&self.root, write.setting) {
                let value = file_value(write.setting, &write.value, &target);
                match put(&target.path, &value) {
                    Ok(()) => done = done.saturating_add(1),
                    Err(e) => failed.push(format!("{}: {e}", target.path.display())),
                }
            }
        }
        outcome(done, failed)
    }

    fn set_saving(&self, saving: Saving, on: bool) -> Result<usize, ApplyError> {
        let files = power_saving::files(&self.root, saving);
        if files.is_empty() {
            return Err(ApplyError::Refused(Refusal::NothingToSet));
        }
        let (mut done, mut failed) = (0_usize, vec![]);
        for file in &files {
            match put(file, saving.value(on)) {
                Ok(()) => done = done.saturating_add(1),
                Err(e) => failed.push(format!("{}: {e}", file.display())),
            }
        }
        outcome(done, failed)
    }

    fn set_charge(&self, mode: Mode) -> Result<usize, ApplyError> {
        let writes = battery_charge::plan(&self.root, mode);
        if writes.is_empty() {
            return Err(ApplyError::Refused(Refusal::NothingToSet));
        }
        let (mut done, mut failed) = (0_usize, vec![]);
        for (file, value) in &writes {
            match put(file, value) {
                Ok(()) => done = done.saturating_add(1),
                Err(e) => failed.push(format!("{}: {e}", file.display())),
            }
        }
        outcome(done, failed)
    }
}

/// What a round of writes came to: the count, or what failed (the first few by name).
fn outcome(done: usize, mut failed: Vec<String>) -> Result<usize, ApplyError> {
    if failed.is_empty() {
        return Ok(done);
    }
    let count = failed.len();
    failed.truncate(MAX_TOLD);
    Err(ApplyError::Failed(format!(
        "{count} not written ({done} written): {}",
        failed.join("; ")
    )))
}

/// What a file is given: boost is `1` or `0`, the other way round for `no_turbo`.
fn file_value(setting: Setting, value: &str, target: &Target) -> String {
    if setting == Setting::Boost {
        let on = value == "on";
        return if on != target.inverted { "1" } else { "0" }.to_owned();
    }
    value.to_owned()
}

/// Writes `value` to a file that is already there: nothing is created. (A file of `/sys`
/// takes the value whole; truncating only matters to a plain file, as in the tests.)
fn put(path: &Path, value: &str) -> std::io::Result<()> {
    OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)?
        .write_all(value.as_bytes())
}

#[cfg(test)]
mod tests;
