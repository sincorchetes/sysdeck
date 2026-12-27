//! The [`ProcessSource`] that walks `/proc`. Every file is read up to a bound and the count of
//! processes has one too (`bounded`): `sysdeckd` lists the processes of every user with this.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use super::{
    ProcessSnapshot, ProcessSource, RawProcess,
    bounded::{self, MOST_MACHINE, MOST_PROCESSES, MOST_SMALL, MOST_STATUS},
    parse,
};
use crate::host::parse as host_parse;

/// What never changes while a process lives, so it is read once.
#[derive(Clone)]
struct Fixed {
    command: String,
    user: String,
    unit: Option<String>,
    cgroup: String,
}

pub struct ProcFsProcesses {
    root: PathBuf,
    users: HashMap<u32, String>,
    fixed: Mutex<HashMap<(u32, u64), Fixed>>,
    /// Only the processes of this user are listed; all of them when `None`.
    only_uid: Option<u32>,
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
            only_uid: None,
        }
    }

    /// Lists only the processes whose real user id is `uid`.
    pub fn owned_by(mut self, uid: u32) -> Self {
        self.only_uid = Some(uid);
        self
    }

    /// Lists only the processes of the user running this program. If that user cannot be
    /// told, it lists none: showing too little is the safe way to fail.
    pub fn for_current_user() -> Self {
        let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
        Self::new().owned_by(parse::uid(&status).unwrap_or(u32::MAX))
    }

    /// `None` when the process is gone or unreadable, which is normal: they come and go
    /// between listing the directory and reading it.
    fn read(&self, pid: u32, cache: &mut HashMap<(u32, u64), Fixed>) -> Option<RawProcess> {
        let dir = self.root.join(pid.to_string());
        let stat = parse::stat(&bounded::read(&dir.join("stat"), MOST_SMALL).ok()?).ok()?;
        let status = bounded::read(&dir.join("status"), MOST_STATUS).ok()?;
        if self
            .only_uid
            .is_some_and(|only| parse::uid(&status) != Some(only))
        {
            return None;
        }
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
            nice: stat.nice,
            resident_bytes: parse::resident_bytes(&status),
            unit: fixed.unit,
            cgroup: fixed.cgroup,
            io: bounded::read(&dir.join("io"), MOST_SMALL)
                .ok()
                .and_then(|text| parse::io(&text)),
        })
    }

    fn read_fixed(&self, dir: &Path, name: &str, status: &str) -> Fixed {
        let text = |file: &str| bounded::read(&dir.join(file), MOST_SMALL).unwrap_or_default();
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
            cgroup: parse::cgroup(&text("cgroup")).unwrap_or_default(),
        }
    }

    fn pids(&self) -> Result<Vec<u32>, String> {
        let entries =
            fs::read_dir(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        Ok(entries
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .take(MOST_PROCESSES)
            .collect())
    }

    fn machine(&self) -> Result<(u64, usize), String> {
        let path = self.root.join("stat");
        let text =
            bounded::read(&path, MOST_MACHINE).map_err(|e| format!("{}: {e}", path.display()))?;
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

#[cfg(test)]
mod tests;
