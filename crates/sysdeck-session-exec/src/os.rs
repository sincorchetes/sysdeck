//! The real machine, through `nix` and the standard library. Every function here is a safe one:
//! the `unsafe` of the system calls is inside `nix`.

use std::{
    ffi::{CString, OsStr},
    fs, io,
    os::{
        fd::OwnedFd,
        unix::{ffi::OsStrExt, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use nix::{
    sys::{prctl::set_pdeathsig, signal::Signal},
    unistd::{
        Gid, Uid, User, chdir, geteuid, getgrouplist, getgroups, getppid, getresgid, getresuid,
        setgid, setgroups, setresgid, setresuid, setsid, setuid,
    },
};

use crate::{Account, Ids, Request, System, journal};

pub struct Os;

fn gid(raw: u32) -> Gid {
    Gid::from_raw(raw)
}

fn uid(raw: u32) -> Uid {
    Uid::from_raw(raw)
}

impl System for Os {
    fn effective_uid(&self) -> u32 {
        geteuid().as_raw()
    }

    fn open_descriptors(&self) -> io::Result<Vec<i32>> {
        let own_listing = PathBuf::from(format!("/proc/{}/fd", std::process::id()));
        let mut open = vec![];
        for entry in fs::read_dir("/proc/self/fd")? {
            let entry = entry?;
            let Some(number) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<i32>().ok())
            else {
                continue;
            };
            // The descriptor that reads this folder is open while it is read, and is ours.
            if fs::read_link(entry.path()).is_ok_and(|target| target == own_listing) {
                continue;
            }
            open.push(number);
        }
        open.sort_unstable();
        Ok(open)
    }

    fn inherited_descriptors(&self) -> io::Result<Vec<i32>> {
        let mut inherited = vec![];
        for number in self.open_descriptors()? {
            if number <= 2 {
                continue;
            }
            // Gone since it was listed: it reaches nothing.
            let Ok(info) = fs::read_to_string(format!("/proc/self/fdinfo/{number}")) else {
                continue;
            };
            if !closes_on_exec(&info) {
                inherited.push(number);
            }
        }
        Ok(inherited)
    }

    fn account(&mut self, name: &str) -> io::Result<Option<Account>> {
        let Some(user) = User::from_name(name).map_err(io::Error::from)? else {
            return Ok(None);
        };
        let c_name = CString::new(name).map_err(|_| io::Error::other("a name with a NUL"))?;
        let groups = getgrouplist(&c_name, user.gid).map_err(io::Error::from)?;
        Ok(Some(Account {
            uid: user.uid.as_raw(),
            gid: user.gid.as_raw(),
            groups: groups.iter().map(|group| group.as_raw()).collect(),
            home: user.dir,
        }))
    }

    fn parent(&mut self) -> u32 {
        u32::try_from(getppid().as_raw()).unwrap_or(0)
    }

    fn set_groups(&mut self, groups: &[u32]) -> io::Result<()> {
        let groups: Vec<Gid> = groups.iter().map(|&group| gid(group)).collect();
        setgroups(&groups).map_err(io::Error::from)
    }

    fn set_gid(&mut self, group: u32) -> io::Result<()> {
        setresgid(gid(group), gid(group), gid(group)).map_err(io::Error::from)
    }

    fn set_uid(&mut self, user: u32) -> io::Result<()> {
        setresuid(uid(user), uid(user), uid(user)).map_err(io::Error::from)
    }

    fn uids(&mut self) -> io::Result<Ids> {
        let ids = getresuid().map_err(io::Error::from)?;
        Ok(Ids {
            real: ids.real.as_raw(),
            effective: ids.effective.as_raw(),
            saved: ids.saved.as_raw(),
        })
    }

    fn gids(&mut self) -> io::Result<Ids> {
        let ids = getresgid().map_err(io::Error::from)?;
        Ok(Ids {
            real: ids.real.as_raw(),
            effective: ids.effective.as_raw(),
            saved: ids.saved.as_raw(),
        })
    }

    fn groups(&mut self) -> io::Result<Vec<u32>> {
        let groups = getgroups().map_err(io::Error::from)?;
        Ok(groups.iter().map(|group| group.as_raw()).collect())
    }

    fn can_become_root_again(&mut self) -> bool {
        setresuid(uid(0), uid(0), uid(0)).is_ok()
            || setuid(uid(0)).is_ok()
            || setresgid(gid(0), gid(0), gid(0)).is_ok()
            || setgid(gid(0)).is_ok()
    }

    fn die_with_parent(&mut self) -> io::Result<()> {
        set_pdeathsig(Signal::SIGTERM).map_err(io::Error::from)
    }

    fn new_session(&mut self) -> io::Result<()> {
        setsid().map(drop).map_err(io::Error::from)
    }

    fn change_directory(&mut self, path: &Path) -> io::Result<()> {
        chdir(path).map_err(io::Error::from)
    }

    fn journal_stream(&mut self, identifier: &str) -> io::Result<OwnedFd> {
        journal::open(Path::new(journal::SOCKET), identifier)
    }

    /// The environment is exactly the one given, and the input is `/dev/null`: it was a pipe that
    /// carried the environment, and the session is not to read it. Both outputs are `output`.
    fn exec(&mut self, request: &Request, output: OwnedFd) -> io::Error {
        let errors = match output.try_clone() {
            Ok(errors) => errors,
            Err(error) => return error,
        };
        let mut command = Command::new(&request.program);
        command.args(&request.args).env_clear();
        command.stdout(output).stderr(errors);
        // The input is the program's own only if the worker asked for it, to leave it a secret.
        command.stdin(if request.keep_input {
            Stdio::inherit()
        } else {
            Stdio::null()
        });
        for (name, value) in &request.env {
            command.env(name, OsStr::from_bytes(value));
        }
        command.exec()
    }
}

/// `O_CLOEXEC` in the `flags` line of `/proc/self/fdinfo/N`, which the kernel writes in octal.
const CLOSE_ON_EXEC: u32 = 0o2_000_000;

/// Whether the descriptor that `info` (its `fdinfo`) describes is closed on `exec`. A line that
/// cannot be read is taken for one that is not: it is refused.
pub(crate) fn closes_on_exec(info: &str) -> bool {
    info.lines()
        .find_map(|line| line.strip_prefix("flags:"))
        .and_then(|flags| u32::from_str_radix(flags.trim(), 8).ok())
        .is_some_and(|flags| flags & CLOSE_ON_EXEC != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_of_close_on_exec_is_read_from_the_octal_line() {
        assert!(closes_on_exec("pos:\t0\nflags:\t02100002\nmnt_id:\t30\n"));
        assert!(closes_on_exec("flags:\t02000000"));
        assert!(!closes_on_exec("pos:\t0\nflags:\t0100002\nmnt_id:\t30\n"));
        assert!(!closes_on_exec("flags:\t01000000"));
        assert!(!closes_on_exec("flags:\tnot octal"));
        assert!(!closes_on_exec("pos:\t0\n"));
    }

    #[test]
    fn a_descriptor_of_the_process_is_told_by_whether_it_closes_on_exec() {
        let listed = Os.inherited_descriptors().unwrap();
        // std opens its files closed on exec.
        let file = std::fs::File::open("/dev/null").unwrap();
        let number = std::os::fd::AsRawFd::as_raw_fd(&file);
        assert!(!Os.inherited_descriptors().unwrap().contains(&number));
        // A copy made with `dup` stays open across exec, and is.
        let kept = nix::unistd::dup(&file).unwrap();
        let kept_number = std::os::fd::AsRawFd::as_raw_fd(&kept);
        assert!(Os.inherited_descriptors().unwrap().contains(&kept_number));
        drop(kept);
        assert!(!Os.inherited_descriptors().unwrap().contains(&kept_number));
        assert!(listed.iter().all(|n| *n > 2));
    }
}
