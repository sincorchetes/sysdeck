//! The [`HostSource`] that reads the files of `/proc`.

use std::{fs, path::PathBuf};

use super::{
    HostSnapshot, HostSource, InterfaceCounters, net, parse,
    pressure::{self, Pressure, Stall},
};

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

    /// The traffic of every interface. A kernel with no networking has no such file, and
    /// that is not an error: there is nothing to show. A file that is there and cannot be
    /// understood is one.
    fn interfaces(&self) -> Result<Vec<InterfaceCounters>, String> {
        let path = self.root.join("net").join("dev");
        match fs::read_to_string(&path) {
            Ok(text) => net::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(_) => Ok(vec![]),
        }
    }

    /// The pressure on one resource. A kernel without PSI has no such file, or refuses to
    /// read it, and that is not an error: the meters simply have nothing to say. A file
    /// that is there and cannot be understood is one.
    fn pressure_of(&self, resource: &str) -> Result<Option<Stall>, String> {
        let path = self.root.join("pressure").join(resource);
        match fs::read_to_string(&path) {
            Ok(text) => pressure::parse(&text)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(_) => Ok(None),
        }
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
            net: self.interfaces()?,
            pressure: Pressure {
                cpu: self.pressure_of("cpu")?,
                memory: self.pressure_of("memory")?,
                io: self.pressure_of("io")?,
            },
        })
    }
}
