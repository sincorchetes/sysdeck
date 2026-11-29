//! The [`HostSource`] that reads the files of `/proc`.

use std::{fs, path::PathBuf};

use super::{HostSnapshot, HostSource, parse};

pub struct ProcHost {
    root: PathBuf,
}

impl ProcHost {
    /// Reads the real `/proc`.
    pub fn new() -> Self {
        Self::at("/proc")
    }

    /// Reads the same files from another directory (used by tests).
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn read(&self, name: &str) -> Result<String, String> {
        let path = self.root.join(name);
        fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl Default for ProcHost {
    fn default() -> Self {
        Self::new()
    }
}

impl HostSource for ProcHost {
    fn snapshot(&self) -> Result<HostSnapshot, String> {
        Ok(HostSnapshot {
            cores: parse::stat(&self.read("stat")?)?,
            memory: parse::meminfo(&self.read("meminfo")?)?,
            load: parse::loadavg(&self.read("loadavg")?)?,
            uptime: parse::uptime(&self.read("uptime")?)?,
        })
    }
}
