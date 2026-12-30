//! The real machine as an unprivileged user can try it: what is read is compared with what
//! `/proc` says, and what only root may do is refused (`EPERM`) and must be said so. What changes
//! the whole process (its session, its folder, the signal at the death of its parent) is tried in
//! a copy of this program started for it. Dropping to a user for real is for the virtual machine
//! (`nix/tests/login.nix`).

use std::process::Command;

use nix::unistd::{getpid, getsid, getuid};

use super::*;

/// A line of `/proc/self/status`, as its words.
fn status(field: &str) -> Vec<String> {
    let text = fs::read_to_string("/proc/self/status").unwrap();
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{field}:")))
        .unwrap();
    line.split_whitespace().map(str::to_owned).collect()
}

/// Root would really become someone else: what is refused is only tried by a user.
fn is_root() -> bool {
    geteuid().is_root()
}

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

#[test]
fn the_ids_the_groups_and_the_parent_are_the_ones_proc_says() {
    let uids: Vec<u32> = status("Uid").iter().map(|id| id.parse().unwrap()).collect();
    let gids: Vec<u32> = status("Gid").iter().map(|id| id.parse().unwrap()).collect();
    assert_eq!(Os.effective_uid(), uids[1]);
    let ids = Os.uids().unwrap();
    assert_eq!([ids.real, ids.effective, ids.saved], uids[..3]);
    let ids = Os.gids().unwrap();
    assert_eq!([ids.real, ids.effective, ids.saved], gids[..3]);
    let mut groups = Os.groups().unwrap();
    groups.sort_unstable();
    let mut said: Vec<u32> = status("Groups")
        .iter()
        .map(|id| id.parse().unwrap())
        .collect();
    said.sort_unstable();
    assert_eq!(groups, said);
    assert_eq!(Os.parent().to_string(), status("PPid")[0]);
}

#[test]
fn an_account_is_found_by_its_name_with_its_ids_and_one_that_is_not_there_is_none() {
    let me = User::from_uid(getuid()).unwrap().unwrap();
    let account = Os.account(&me.name).unwrap().unwrap();
    assert_eq!(
        (account.uid, account.gid),
        (me.uid.as_raw(), me.gid.as_raw())
    );
    assert!(account.groups.contains(&me.gid.as_raw()));
    assert_eq!(account.home, me.dir);
    assert!(Os.account("no-such-user-of-sysdeck").unwrap().is_none());
}

#[test]
fn a_user_cannot_take_the_ids_of_root_and_is_told_so() {
    if is_root() {
        return;
    }
    assert!(Os.set_uid(0).is_err());
    assert!(Os.set_gid(0).is_err());
    assert!(Os.set_groups(&[0]).is_err());
    assert!(!Os.can_become_root_again());
    // Nothing changed.
    assert_eq!(Os.effective_uid(), geteuid().as_raw());
}

/// Run by the next test as a program of its own; by itself, in a run of the tests, it has nothing
/// to do and passes.
#[test]
fn the_process_probe() {
    if std::env::var_os(PROBE).is_none() {
        return;
    }
    Os.new_session().unwrap();
    assert_eq!(getsid(None).unwrap(), getpid(), "a session of its own");
    Os.change_directory(Path::new("/")).unwrap();
    assert_eq!(std::env::current_dir().unwrap(), Path::new("/"));
    Os.die_with_parent().unwrap();
    assert_eq!(
        nix::sys::prctl::get_pdeathsig().unwrap(),
        Some(Signal::SIGTERM)
    );
    std::process::exit(PROBED);
}

const PROBE: &str = "SYSDECK_SESSION_EXEC_PROBE";
const PROBED: i32 = 42;

#[test]
fn the_session_the_folder_and_the_end_with_the_parent_are_those_of_the_process() {
    let ran = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "os::tests::the_process_probe", "--nocapture"])
        .env(PROBE, "1")
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    assert_eq!(
        ran.status.code(),
        Some(PROBED),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
