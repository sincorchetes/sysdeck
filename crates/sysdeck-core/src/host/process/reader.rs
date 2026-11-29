//! The [`ProcessSource`] that walks `/proc`.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use super::{ProcessSnapshot, ProcessSource, RawProcess, parse};
use crate::host::parse as host_parse;

/// What never changes while a process lives, so it is read once.
#[derive(Clone)]
struct Fixed {
    command: String,
    user: String,
    unit: Option<String>,
}

pub struct ProcFsProcesses {
    root: PathBuf,
    users: HashMap<u32, String>,
    fixed: Mutex<HashMap<(u32, u64), Fixed>>,
}

impl ProcFsProcesses {
    /// Reads the real `/proc` and `/etc/passwd`.
    pub fn new() -> Self {
        Self::at("/proc", "/etc/passwd")
    }

    /// Reads the same files from other places (used by tests). A missing passwd file
    /// only means users are shown by number.
    pub fn at(root: impl Into<PathBuf>, passwd: impl AsRef<Path>) -> Self {
        let users =
            fs::read_to_string(passwd).map_or_else(|_| HashMap::new(), |t| parse::passwd(&t));
        Self {
            root: root.into(),
            users,
            fixed: Mutex::default(),
        }
    }

    /// `None` when the process is gone or unreadable, which is normal: they come and go
    /// between listing the directory and reading it.
    fn read(&self, pid: u32, cache: &mut HashMap<(u32, u64), Fixed>) -> Option<RawProcess> {
        let dir = self.root.join(pid.to_string());
        let stat = parse::stat(&fs::read_to_string(dir.join("stat")).ok()?).ok()?;
        let status = fs::read_to_string(dir.join("status")).ok()?;
        let key = (pid, stat.start_ticks);
        let fixed = cache
            .entry(key)
            .or_insert_with(|| self.read_fixed(&dir, &stat.name, &status))
            .clone();
        Some(RawProcess {
            pid,
            parent: stat.parent,
            name: stat.name,
            command: fixed.command,
            state: stat.state,
            threads: stat.threads,
            user: fixed.user,
            cpu_ticks: stat.cpu_ticks,
            start_ticks: stat.start_ticks,
            resident_bytes: parse::resident_bytes(&status),
            unit: fixed.unit,
        })
    }

    fn read_fixed(&self, dir: &Path, name: &str, status: &str) -> Fixed {
        let text = |file: &str| fs::read_to_string(dir.join(file)).unwrap_or_default();
        let user = parse::uid(status).map_or_else(String::new, |uid| {
            self.users
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string())
        });
        Fixed {
            command: parse::command(&text("cmdline"), name),
            user,
            unit: parse::unit(&text("cgroup")),
        }
    }

    fn pids(&self) -> Result<Vec<u32>, String> {
        let entries =
            fs::read_dir(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        Ok(entries
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .collect())
    }

    fn machine(&self) -> Result<(u64, usize), String> {
        let path = self.root.join("stat");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let cores = host_parse::stat(&text)?;
        Ok((cores.iter().map(|c| c.total).sum(), cores.len()))
    }
}

impl Default for ProcFsProcesses {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessSource for ProcFsProcesses {
    fn snapshot(&self) -> Result<ProcessSnapshot, String> {
        let (machine_ticks, cores) = self.machine()?;
        let mut cache = self.fixed.lock().map_err(|e| e.to_string())?;
        let mut processes: Vec<RawProcess> = self
            .pids()?
            .into_iter()
            .filter_map(|pid| self.read(pid, &mut cache))
            .collect();
        processes.sort_by_key(|p| p.pid);
        // Forget the processes that ended.
        let alive: std::collections::HashSet<_> =
            processes.iter().map(|p| (p.pid, p.start_ticks)).collect();
        cache.retain(|key, _| alive.contains(key));
        Ok(ProcessSnapshot {
            processes,
            machine_ticks,
            cores,
        })
    }
}
