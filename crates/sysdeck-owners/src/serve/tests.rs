use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::PathBuf,
    process::Command,
};

use rustix::process::{Pid, PidfdFlags, pidfd_open};

use super::*;

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

fn pidfd_of(pid: u32) -> OwnedFd {
    let pid = Pid::from_raw(i32::try_from(pid).unwrap()).unwrap();
    pidfd_open(pid, PidfdFlags::empty()).unwrap()
}

#[test]
fn a_process_that_exited_is_said_to_have_and_one_that_runs_is_not() {
    assert!(!has_exited(&pidfd_of(std::process::id())));
    let mut child = Command::new("true").spawn().unwrap();
    let pidfd = pidfd_of(child.id());
    child.wait().unwrap();
    assert!(has_exited(&pidfd));
}

/// A `/proc` of the test in which process 7 runs a file named `x` that this user keeps, with
/// nothing else in it: the door would let it in.
struct Proc(PathBuf);

impl Proc {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("sysdeck-serve-door-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        let exe = bin.join("x");
        fs::write(&exe, b"x").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let process = root.join("7");
        fs::create_dir_all(&process).unwrap();
        symlink(&exe, process.join("exe")).unwrap();
        // Process 7 and the probe live in the same mount namespace.
        for who in ["7", "self"] {
            let ns = root.join(who).join("ns");
            fs::create_dir_all(&ns).unwrap();
            symlink("mnt:[4026531841]", ns.join("mnt")).unwrap();
        }
        fs::write(process.join("status"), "TracerPid:\t0\n").unwrap();
        fs::write(process.join("environ"), b"HOME=/x\0").unwrap();
        let meta = fs::metadata(&exe).unwrap();
        let line = format!(
            "1-2 r-xp 0 {:02x}:{:02x} {} {}\n",
            rustix::fs::major(meta.dev()),
            rustix::fs::minor(meta.dev()),
            meta.ino(),
            exe.display()
        );
        fs::write(process.join("maps"), line).unwrap();
        Self(root)
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_door_looks_only_at_the_process_whose_descriptor_it_was_given() {
    let proc = Proc::new();
    let mut other = Command::new("sleep").arg("10").spawn().unwrap();
    let descriptor = pidfd_of(other.id());
    // Process 7 of that `/proc` would come in, but the descriptor is of another process.
    let look = answer_door(&descriptor, 7, &proc.0, me(), &["x"]);
    let _ = (other.kill(), other.wait());
    assert_eq!(look, Err(Denied::Unknown));
    assert_eq!(at_the_door(&proc.0, 7, me(), &["x"]), Ok(Look::Owner));
}
