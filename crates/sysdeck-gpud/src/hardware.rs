//! How a limit reaches the card. The service only knows this trait, so the kernel can be
//! replaced by a fake in the tests.

use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use sysdeck_core::gpu_power::{Card, microwatts, sysfs};

pub trait Hardware {
    /// The card at PCI address `id`, as it is now, if the machine has one that takes a limit.
    fn card(&self, id: &str) -> Option<Card>;
    /// Sets the limit of the card, in watts. The caller has already checked it.
    fn write(&self, id: &str, watts: u32) -> Result<(), String>;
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

    fn root(&self) -> &Path {
        &self.root
    }
}

impl Hardware for Kernel {
    fn card(&self, id: &str) -> Option<Card> {
        sysfs::card(self.root(), id).map(|(card, _)| card)
    }

    fn write(&self, id: &str, watts: u32) -> Result<(), String> {
        let (_, file) = sysfs::card(self.root(), id).ok_or("the card is not there")?;
        // Never created: a file that is not there means the driver does not take a limit.
        let mut cap = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&file)
            .map_err(|e| format!("cannot write the limit ({e}); is the udev rule in place?"))?;
        cap.write_all(microwatts(watts).to_string().as_bytes())
            .map_err(|e| format!("the card refused the limit ({e})"))
    }
}

#[cfg(test)]
mod tests;
