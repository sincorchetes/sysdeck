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
        let stat = parse::stat(&fs::read_to_string(dir.join("stat")).ok()?).ok()?;
        let status = fs::read_to_string(dir.join("status")).ok()?;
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
            io: fs::read_to_string(dir.join("io"))
                .ok()
                .and_then(|text| parse::io(&text)),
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
            cgroup: parse::cgroup(&text("cgroup")).unwrap_or_default(),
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// A fake `/proc` with a machine `stat` and the given processes (pid, name, uid).
    fn fake_proc(processes: &[(u32, &str, u32)]) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-core-proc-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("stat"),
            "cpu  10 0 10 80 0 0 0 0 0 0\ncpu0 10 0 10 80 0 0 0 0 0 0\n",
        )
        .unwrap();
        for (pid, name, uid) in processes {
            let process = dir.join(pid.to_string());
            fs::create_dir_all(&process).unwrap();
            let stat =
                format!("{pid} ({name}) S 1 {pid} {pid} 0 -1 0 0 0 0 0 5 5 0 0 20 0 2 0 1000 0 0");
            fs::write(process.join("stat"), stat).unwrap();
            let status = format!("Uid:\t{uid}\t{uid}\t{uid}\t{uid}\nVmRSS:\t 64 kB\n");
            fs::write(process.join("status"), status).unwrap();
        }
        dir
    }

    fn names(source: &ProcFsProcesses) -> Vec<String> {
        let snapshot = source.snapshot().unwrap();
        snapshot.processes.into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn every_process_is_listed_by_default() {
        let root = fake_proc(&[(1, "init", 0), (20, "mine", 1000), (30, "theirs", 1001)]);
        let source = ProcFsProcesses::at(&root, "/nonexistent");
        assert_eq!(names(&source), ["init", "mine", "theirs"]);
    }

    #[test]
    fn only_the_processes_of_one_user_can_be_asked_for() {
        let root = fake_proc(&[(1, "init", 0), (20, "mine", 1000), (30, "theirs", 1001)]);
        let source = ProcFsProcesses::at(&root, "/nonexistent").owned_by(1000);
        assert_eq!(names(&source), ["mine"]);
    }

    #[test]
    fn a_user_with_no_processes_lists_none() {
        let root = fake_proc(&[(1, "init", 0)]);
        let source = ProcFsProcesses::at(&root, "/nonexistent").owned_by(4242);
        assert!(names(&source).is_empty());
    }

    #[test]
    fn the_io_of_a_process_is_read_when_the_file_can_be_and_missing_when_not() {
        let root = fake_proc(&[(20, "mine", 1000), (30, "theirs", 1001)]);
        fs::write(
            root.join("20").join("io"),
            "rchar: 9\nread_bytes: 4096\nwrite_bytes: 512\n",
        )
        .unwrap();
        let snapshot = ProcFsProcesses::at(&root, "/nonexistent")
            .snapshot()
            .unwrap();

        let io = |pid| snapshot.processes.iter().find(|p| p.pid == pid).unwrap().io;

        assert_eq!(
            io(20),
            Some(crate::host::process::IoCounters {
                read_bytes: 4096,
                write_bytes: 512
            })
        );
        assert_eq!(io(30), None, "no readable file, as for another user");
    }

    #[test]
    fn the_current_user_sees_this_process_and_only_their_own() {
        let source = ProcFsProcesses::for_current_user();
        let snapshot = source.snapshot().unwrap();
        assert!(
            snapshot
                .processes
                .iter()
                .any(|p| p.pid == std::process::id())
        );
        let own = fs::read_to_string("/proc/self/status").unwrap();
        let own_uid = parse::uid(&own).unwrap();
        for process in &snapshot.processes {
            let status = fs::read_to_string(format!("/proc/{}/status", process.pid));
            if let Ok(status) = status {
                assert_eq!(parse::uid(&status), Some(own_uid), "{}", process.name);
            }
        }
    }
}
