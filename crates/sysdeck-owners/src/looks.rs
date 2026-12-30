//! What the probe looks at when a program comes to the door of a service (`door`), besides the
//! rule of an owner (`of_process`): that nothing else is in it. A program of the user that starts
//! an owner could otherwise have its own code run inside it, and the door would let that code in
//! (`docs/design/keyring.md`, "The door"):
//!
//! - a tracer (`TracerPid` of `/proc/<pid>/status`);
//! - what the loader was told to load or to look in (`LD_PRELOAD`, `LD_AUDIT`, `LD_LIBRARY_PATH` in
//!   the environment it was started with): every path there must be kept by root, as the owner's
//!   own file is, and a library path may not name the folder the program runs in (an empty part);
//! - what is mapped to be run (`/proc/<pid>/maps`): every executable mapping is a file kept by root
//!   in the mount namespace of the probe (so that its path is the file it names), and none is
//!   anonymous or a `memfd`.
//!
//! A process whose file cannot be read any more (it made its memory private after it was looked
//! at once) is `Private`, if nothing traces it: from then on nobody but root can trace it or write
//! to its memory.

use std::{collections::HashSet, fs::File, io::Read, os::unix::fs::MetadataExt, path::Path};

use crate::{Denied, OTHERS_WRITE, ROOT, cause_of, of_process};

/// The most of `status` that is read: it is a few kilobytes.
const MOST_STATUS: u64 = 16_384;
/// The most of the environment that is read; a larger one is not looked through.
pub(crate) const MOST_ENVIRONMENT: u64 = 1_048_576;
/// The most of the list of mappings that is read; a larger one is not looked through.
pub(crate) const MOST_MAPS: u64 = 8_388_608;
/// The variables of the environment through which the loader runs code or finds it.
const LOADER: [&str; 3] = ["LD_PRELOAD", "LD_AUDIT", "LD_LIBRARY_PATH"];
/// The mappings of the kernel itself, which are executable and are no file.
const OF_THE_KERNEL: [&str; 2] = ["[vdso]", "[vsyscall]"];

/// What the door is told of a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// It runs an owner's file, and nothing else is in it.
    Owner,
    /// Its file cannot be read any more (its memory is private), and nothing traces it.
    Private,
}

/// The look of the door at the process `pid`, under the `/proc` at `proc`.
pub fn at_the_door(proc: &Path, pid: u32, trusted: u32, names: &[&str]) -> Result<Look, Denied> {
    let folder = proc.join(pid.to_string());
    let status = read_bounded(&folder.join("status"), MOST_STATUS)
        .map_err(|error| refused(pid, "its status", cause_of(&error)))?;
    if tracer_of(&status) != Some(0) {
        return Err(refused(
            pid,
            "it",
            "is traced, or its tracer cannot be read",
        ));
    }
    match std::fs::read_link(folder.join("exe")) {
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            return Ok(Look::Private);
        }
        _ => {}
    }
    of_process(proc, pid, trusted, names)?;
    if !shares_the_mounts(&folder, &proc.join("self")) {
        return Err(refused(pid, "it", "lives in a mount namespace of its own"));
    }
    let environment = read_bounded(&folder.join("environ"), MOST_ENVIRONMENT)
        .map_err(|error| refused(pid, "its environment", cause_of(&error)))?;
    if let Some(why) = loader_told_of_what_is_not_kept(&environment, trusted) {
        return Err(refused(pid, "its environment", why));
    }
    let maps = read_bounded(&folder.join("maps"), MOST_MAPS)
        .map_err(|error| refused(pid, "its mappings", cause_of(&error)))?;
    let maps = String::from_utf8(maps).map_err(|_| refused(pid, "its mappings", "are not text"))?;
    if let Some(why) = maps_run_what_is_not_kept(&maps, trusted) {
        return Err(refused(pid, "its mappings", why));
    }
    Ok(Look::Owner)
}

fn refused(pid: u32, what: &str, why: &str) -> Denied {
    eprintln!("sysdeck-owners: pid {pid} is not let in at the door: {what} {why}");
    Denied::Unknown
}

/// The file at `path`, refused if it is longer than `most`.
fn read_bounded(path: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(std::io::ErrorKind::FileTooLarge.into());
    }
    Ok(bytes)
}

/// The pid of the tracer that `status` says, 0 for none; nothing if it is not said.
pub(crate) fn tracer_of(status: &[u8]) -> Option<u32> {
    let status = std::str::from_utf8(status).ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("TracerPid:"))?;
    line.trim().parse().ok()
}

/// Kept as an owner's file is: by root or by `trusted`, and written by nobody else.
fn is_kept(path: &Path, trusted: u32) -> Option<std::fs::Metadata> {
    let meta = std::fs::metadata(path).ok()?;
    let owner_ok = meta.uid() == ROOT || meta.uid() == trusted;
    (owner_ok && meta.mode() & OTHERS_WRITE == 0).then_some(meta)
}

/// Why the environment `NAME=value\0...` tells the loader of a path that is not kept, if it does.
pub(crate) fn loader_told_of_what_is_not_kept(
    environment: &[u8],
    trusted: u32,
) -> Option<&'static str> {
    for entry in environment.split(|byte| *byte == 0) {
        let Ok(entry) = std::str::from_utf8(entry) else {
            continue;
        };
        let Some((name, value)) = entry.split_once('=') else {
            continue;
        };
        if !LOADER.contains(&name) {
            continue;
        }
        let library_path = name == "LD_LIBRARY_PATH";
        let separators: &[char] = if library_path {
            &[':', ';']
        } else {
            &[':', ' ']
        };
        for part in value.split(separators) {
            if part.is_empty() {
                // In a library path an empty part is the folder the program runs in.
                if library_path {
                    return Some("has an empty part in LD_LIBRARY_PATH");
                }
                continue;
            }
            // A bare name in LD_PRELOAD is looked for where libraries are, which is checked.
            if !library_path && !part.contains('/') {
                continue;
            }
            if !part.starts_with('/') || is_kept(Path::new(part), trusted).is_none() {
                return Some("names a path for the loader that root does not keep");
            }
        }
    }
    None
}

/// Why the mappings `maps` run something that is not a kept file, if they do.
pub(crate) fn maps_run_what_is_not_kept(maps: &str, trusted: u32) -> Option<&'static str> {
    let mut seen = HashSet::new();
    for line in maps.lines() {
        let mut fields = line.splitn(6, ' ');
        let (_, Some(perms), _, Some(dev), Some(inode)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Some("cannot be read as mappings");
        };
        if perms.as_bytes().get(2) != Some(&b'x') {
            continue;
        }
        let path = fields.next().unwrap_or("").trim_start();
        if OF_THE_KERNEL.contains(&path) {
            continue;
        }
        if !path.starts_with('/') || path.ends_with(" (deleted)") {
            return Some("run something that is no file at its path");
        }
        if !seen.insert((dev, inode, path)) {
            continue;
        }
        if is_kept(Path::new(path), trusted).is_none() {
            return Some("run a file that root does not keep");
        }
    }
    None
}

/// Whether the process whose folder of `/proc` is `folder` lives in the mount namespace of this
/// one. Only then is a path of its mappings the file it names here: in a namespace of its own a
/// program can mount a library of the user over a path of root's, and the path would pass. The
/// device and inode that `maps` writes are not compared instead: on an overlay (a store mounted
/// over another, as a virtual machine has it) they are those of the layer under it.
fn shares_the_mounts(folder: &Path, own: &Path) -> bool {
    let theirs = std::fs::read_link(folder.join("ns/mnt"));
    let ours = std::fs::read_link(own.join("ns/mnt"));
    matches!((theirs, ours), (Ok(theirs), Ok(ours)) if theirs == ours)
}

#[cfg(test)]
mod tests;
