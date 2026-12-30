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
    bounded::{
        self, MOST_LISTED_TEXT, MOST_MACHINE, MOST_PROCESSES, MOST_SMALL, MOST_STATUS, MOST_TEXT,
    },
    parse,
};
use crate::host::parse as host_parse;

/// A process as long as it runs the same program: its pid, when it started and its name. An
/// `exec` gives it another name (in most cases), and so another command line.
type Run = (u32, u64, String);

/// The command lines already read, kept while their process runs the same program. The user,
/// the cgroup and the unit are not kept: a `setuid` and a move to another cgroup change them in
/// a process that goes on.
type Commands = HashMap<Run, String>;

pub struct ProcFsProcesses {
    root: PathBuf,
    users: HashMap<u32, String>,
    commands: Mutex<Commands>,
    /// The most bytes of text of one list: `MOST_LISTED_TEXT`, less in a test.
    most_text: usize,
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
            commands: Mutex::default(),
            most_text: MOST_LISTED_TEXT,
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
    /// between listing the directory and reading it. `room` is what is left of
    /// `MOST_LISTED_TEXT`; a process that does not fit in it is listed by its name alone.
    fn read(&self, pid: u32, cache: &mut Commands, room: &mut usize) -> Option<RawProcess> {
        let dir = self.root.join(pid.to_string());
        let stat = parse::stat(&bounded::read(&dir.join("stat"), MOST_SMALL).ok()?).ok()?;
        let status = bounded::read(&dir.join("status"), MOST_STATUS).ok()?;
        if self
            .only_uid
            .is_some_and(|only| parse::uid(&status) != Some(only))
        {
            return None;
        }
        let run = (pid, stat.start_ticks, stat.name.clone());
        let known = cache.get(&run).cloned();
        let command = known
            .clone()
            .unwrap_or_else(|| parse::command(&text_of(&dir, "cmdline"), &stat.name));
        let groups = text_of(&dir, "cgroup");
        let mut unit = parse::unit(&groups);
        let mut cgroup = parse::cgroup(&groups).unwrap_or_default();
        let cost = command
            .len()
            .saturating_add(cgroup.len())
            .saturating_add(unit.as_ref().map_or(0, String::len));
        let command = if cost <= *room {
            *room = room.saturating_sub(cost);
            if known.is_none() {
                cache.insert(run, command.clone());
            }
            command
        } else {
            unit = None;
            cgroup.clear();
            stat.name.clone()
        };
        Some(RawProcess {
            pid,
            parent: stat.parent,
            name: stat.name,
            command,
            state: stat.state,
            threads: stat.threads,
            user: self.user_of(&status),
            cpu_ticks: stat.cpu_ticks,
            start_ticks: stat.start_ticks,
            nice: stat.nice,
            resident_bytes: parse::resident_bytes(&status),
            unit,
            cgroup,
            io: bounded::read(&dir.join("io"), MOST_SMALL)
                .ok()
                .and_then(|text| parse::io(&text)),
        })
    }

    /// The name of the real user of a process, as `status` says it now.
    fn user_of(&self, status: &str) -> String {
        parse::uid(status).map_or_else(String::new, |uid| {
            self.users
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string())
        })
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

/// A file of a process that its owner writes, up to `MOST_TEXT`; empty when it cannot be read.
fn text_of(dir: &Path, file: &str) -> String {
    bounded::read(&dir.join(file), MOST_TEXT).unwrap_or_default()
}

impl Default for ProcFsProcesses {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessSource for ProcFsProcesses {
    fn snapshot(&self) -> Result<ProcessSnapshot, String> {
        let (machine_ticks, cores) = self.machine()?;
        let mut cache = self.commands.lock().map_err(|e| e.to_string())?;
        let mut pids = self.pids()?;
        // In order, so that the processes left with their name alone are the last ones.
        pids.sort_unstable();
        let mut room = self.most_text;
        let processes: Vec<RawProcess> = pids
            .into_iter()
            .filter_map(|pid| self.read(pid, &mut cache, &mut room))
            .collect();
        // Forget the programs that are no longer run.
        let alive: std::collections::HashSet<Run> = processes
            .iter()
            .map(|p| (p.pid, p.start_ticks, p.name.clone()))
            .collect();
        cache.retain(|run, _| alive.contains(run));
        Ok(ProcessSnapshot {
            processes,
            machine_ticks,
            cores,
        })
    }
}

#[cfg(test)]
mod tests;
