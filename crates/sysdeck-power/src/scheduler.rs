//! The scheduler of the CPU, read from `/sys` and `/proc`.
//!
//! The kernel's sched_ext lets a program of user space be the scheduler (`scx_lavd` and
//! others). The kernel says whether one is in charge and its name; which program it is, and
//! how it was started, is found in `/proc`. Both are readable by anyone, so nothing here needs
//! a privilege. What comes from there is untrusted: files are read up to a small size and what
//! is shown is cleaned and cut.

use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use crate::model::clean;

/// How much of a file is read.
const MAX_FILE: u64 = 1024;
/// Most processes looked at when finding the scheduler.
const MAX_PROCESSES: usize = 8192;

/// What the kernel and `/proc` say of the scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub running: bool,
    pub switch_all: Option<bool>,
    pub rejected: Option<u64>,
    pub pid: Option<u32>,
    pub args: Option<String>,
}

fn text(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The scheduler, or `None` if this kernel has no sched_ext.
pub fn read(sys: &Path, proc: &Path) -> Option<Found> {
    let ext = sys.join("kernel/sched_ext");
    let running = text(&ext.join("state"))?.trim() == "enabled";
    let name = if running {
        text(&ext.join("root/ops"))
            .map(|n| clean(n.trim()))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let pid = running.then(|| program(proc, &name)).flatten();
    Some(Found {
        running,
        switch_all: text(&ext.join("switch_all")).map(|t| t.trim() == "1"),
        rejected: text(&ext.join("nr_rejected")).and_then(|t| t.trim().parse().ok()),
        args: pid.and_then(|pid| arguments(proc, pid)),
        pid,
        name,
    })
}

/// The process that is the scheduler: its name is `scx_` and the first word of the name of the
/// scheduler (`lavd_1.1.4_x86_64` is `scx_lavd`).
fn program(proc: &Path, name: &str) -> Option<u32> {
    let wanted = format!("scx_{}", name.split('_').next().filter(|w| !w.is_empty())?);
    fs::read_dir(proc)
        .ok()?
        .flatten()
        .take(MAX_PROCESSES)
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            (text(&entry.path().join("comm"))?.trim() == wanted).then_some(pid)
        })
        .min()
}

/// How the program was started, without the program itself.
fn arguments(proc: &Path, pid: u32) -> Option<String> {
    let line = text(&proc.join(pid.to_string()).join("cmdline"))?;
    let rest: Vec<&str> = line.split('\0').skip(1).filter(|a| !a.is_empty()).collect();
    Some(clean(&rest.join(" "))).filter(|a| !a.is_empty())
}

#[cfg(test)]
mod tests;
