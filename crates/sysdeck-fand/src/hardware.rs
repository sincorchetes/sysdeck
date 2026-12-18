//! How a fan is held and given back. The service only knows this trait, so the kernel can be
//! replaced by a fake in the tests.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use sysdeck_core::fan::{
    Control, Fan, pwm_of,
    sysfs::{controls, fans, hottest},
};

/// What `pwmN_enable` is set to when the chip had no control worth going back to.
const CHIP_CONTROL: u32 = 2;

pub trait Hardware {
    /// The fans of the machine, as they are now.
    fn fans(&self) -> Vec<Fan>;
    /// The highest temperature any chip reports.
    fn hottest(&self) -> Option<f64>;
    /// Holds the fan at a speed, or gives it back to the chip.
    fn apply(&self, fan: &str, control: Control) -> Result<(), String>;
}

/// The kernel, through `/sys` (or a tree laid out like it). What a chip did before a fan was
/// taken is kept in `memory`, a folder that lives as long as the machine is up, so that it can
/// be given back even by a service that was restarted.
pub struct Kernel {
    root: PathBuf,
    memory: PathBuf,
}

impl Default for Kernel {
    fn default() -> Self {
        Self::at("/sys".into(), "/run/sysdeck-fan".into())
    }
}

impl Kernel {
    pub fn at(root: PathBuf, memory: PathBuf) -> Self {
        Self { root, memory }
    }

    fn remembered(&self, fan: &str) -> PathBuf {
        self.memory.join(fan)
    }
}

impl Hardware for Kernel {
    fn fans(&self) -> Vec<Fan> {
        fans(&self.root, &[])
    }

    fn hottest(&self) -> Option<f64> {
        hottest(&self.root)
    }

    fn apply(&self, fan: &str, control: Control) -> Result<(), String> {
        let files = controls(&self.root, fan).ok_or_else(|| "there is no such fan".to_owned())?;
        match control {
            Control::Manual(percent) => {
                self.remember(fan, &files.enable)?;
                put(&files.enable, "1")?;
                put(&files.pwm, &pwm_of(percent).to_string())
            }
            Control::Automatic => {
                let before = fs::read_to_string(self.remembered(fan))
                    .ok()
                    .and_then(|t| t.trim().parse::<u32>().ok())
                    .filter(|v| *v > 1)
                    .unwrap_or(CHIP_CONTROL);
                put(&files.enable, &before.to_string())?;
                let _ = fs::remove_file(self.remembered(fan));
                Ok(())
            }
        }
    }
}

impl Kernel {
    /// Writes down what the chip was doing before, the first time a fan is taken. A fan that
    /// is already by hand (somebody else's doing) has nothing worth going back to.
    fn remember(&self, fan: &str, enable: &Path) -> Result<(), String> {
        let file = self.remembered(fan);
        let now = fs::read_to_string(enable)
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok());
        let before = now.filter(|v| *v > 1).unwrap_or(CHIP_CONTROL);
        fs::create_dir_all(&self.memory).map_err(|e| e.to_string())?;
        // Made only if it is not there, in one step: a second request that arrives at the same
        // time finds it made, and the first thing written down is kept.
        let made = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file);
        match made {
            Ok(mut made) => made
                .write_all(before.to_string().as_bytes())
                .map_err(|e| e.to_string()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// The fans that were taken and not given back, by id.
    pub fn taken(&self) -> Vec<String> {
        fs::read_dir(&self.memory)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    }
}

/// Writes `value` to a file that is already there: nothing is created.
fn put(path: &Path, value: &str) -> Result<(), String> {
    OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
        .and_then(|mut file| file.write_all(value.as_bytes()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests;
