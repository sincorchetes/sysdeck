//! The program as systemd runs it: one end of a socket as standard input and output, and tools that
//! are scripts which write what they were asked to a log. The table of mounts is the real one, in
//! which the scripted tools make no mount: what is looked at here is what is refused, what is asked of
//! the tools, and what is made in the folder of the mounts.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-run-btrfs");
const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
const HOME: &str = "1aa71392-2c05-d64a-a03f-37245336b958";

struct Bench {
    dir: TempDir,
}

impl Bench {
    fn new(volumes: &str) -> Self {
        let dir = TempDir::new("btrfs-run-bin");
        for sub in ["bin", "mnt"] {
            fs::create_dir(dir.path().join(sub)).unwrap();
        }
        fs::write(dir.path().join("volumes"), volumes).unwrap();
        let bench = Self { dir };
        let log = bench.path("log");
        for name in ["mount", "umount"] {
            bench.tool(name, &format!("echo \"{name} $*\" >> {}", log.display()));
        }
        // What `btrfs filesystem show <uuid>` says of the disks, which the mount class asks before it mounts.
        let log_line = format!("echo \"btrfs $*\" >> {}", log.display());
        let disks =
            format!("printf 'Label: none  uuid: {FS}\\n\\tdevid 1 size 1 used 1 path /dev/vdb\\n'");
        bench.tool(
            "btrfs",
            &format!("{log_line}\nif [ \"$1 $2\" = \"filesystem show\" ]; then {disks}; fi"),
        );
        bench
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn root(&self) -> PathBuf {
        self.path("mnt")
    }

    fn tool(&self, name: &str, script: &str) {
        let path = self.path("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn log(&self) -> Vec<String> {
        fs::read_to_string(self.path("log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn run(&self, args: &[&str], request: &str) -> (Option<i32>, String, String) {
        let (mut client, server) = UnixStream::pair().unwrap();
        let mut child = Command::new(BIN)
            .args(args)
            .args(["--bin-dir", self.path("bin").to_str().unwrap()])
            .args(["--mount-root", self.root().to_str().unwrap()])
            .args(["--volumes", self.path("volumes").to_str().unwrap()])
            .stdin(Stdio::from(std::os::fd::OwnedFd::from(
                server.try_clone().unwrap(),
            )))
            .stdout(Stdio::from(std::os::fd::OwnedFd::from(server)))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = client.write_all(request.as_bytes());
        let _ = client.shutdown(std::net::Shutdown::Write);
        let mut reply = String::new();
        let _ = client.read_to_string(&mut reply);
        let status = child.wait().unwrap().code();
        let mut said = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut said)
            .unwrap();
        (status, reply, said)
    }
}

fn listed() -> String {
    format!("btrfs:{FS}/@home /home\n")
}

#[test]
fn the_mount_class_mounts_the_top_level_with_the_options_of_the_class_in_a_folder_it_makes() {
    let bench = Bench::new(&listed());
    let top = bench.root().join("00000000000000ab-top");
    let line = format!("bmounttop fs={FS} at={}\n", top.display());
    let (status, reply, said) = bench.run(&["btrfs-mount"], &line);
    assert_eq!((status, reply.as_str()), (Some(0), "OK\n"), "{said}");
    assert_eq!(said.trim(), "served bmounttop");
    assert_eq!(
        bench.log(),
        [
            format!("btrfs filesystem show {FS}"),
            format!(
                "mount -t btrfs -o subvolid=5,nosuid,nodev,noexec UUID={FS} {}",
                top.display()
            )
        ]
    );
    assert!(top.is_dir(), "the folder of the mount is made");
    assert_eq!(
        fs::metadata(&top).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn the_mount_class_holds_every_place_to_the_folder_of_the_runs_and_runs_no_command_for_the_rest() {
    let bench = Bench::new(&listed());
    let outside = TempDir::new("btrfs-run-outside");
    let elsewhere = outside.path().join("00000000000000ab-top");
    let root = bench.root();
    let cases = [
        format!("bmounttop fs={FS} at={}\n", elsewhere.display()),
        format!("bmounttop fs={FS} at={}/x-top\n", root.display()),
        format!("bmounttop fs={FS} at={}/00000000000000ab\n", root.display()),
        "bunmount at=/proc\n".to_owned(),
        format!("bmounted dir={}\n", outside.path().display()),
    ];
    for line in cases {
        let (status, reply, _) = bench.run(&["btrfs-mount"], &line);
        assert_eq!(
            (status, reply.as_str()),
            (Some(0), "ERR failed\n"),
            "{line}"
        );
    }
    assert!(bench.log().is_empty(), "{:?}", bench.log());
    assert!(!elsewhere.exists());
    let (_, reply, _) = bench.run(
        &["btrfs-mount"],
        &format!("bmounted dir={}\n", root.display()),
    );
    assert_eq!(
        reply, "OK count=0\n",
        "the real table has no mount of a run"
    );
}

#[test]
fn a_class_refuses_the_work_of_the_other_and_runs_no_command() {
    let bench = Bench::new(&listed());
    let top = bench.root().join("00000000000000ab-top");
    let mount = format!("bmounttop fs={FS} at={}\n", top.display());
    let (status, reply, said) = bench.run(&["btrfs-snapshot"], &mount);
    assert_eq!((status, reply.as_str()), (Some(1), "ERR failed\n"));
    assert!(said.contains("not a request of this class"), "{said}");
    let inspect = format!("binspect top={} fs={FS} subvolume=@home\n", top.display());
    let (status, reply, _) = bench.run(&["btrfs-mount"], &inspect);
    assert_eq!((status, reply.as_str()), (Some(1), "ERR failed\n"));
    assert!(bench.log().is_empty(), "{:?}", bench.log());
}

#[test]
fn the_snapshot_class_does_not_touch_a_subvolume_or_a_file_system_that_is_not_in_its_list() {
    let bench = Bench::new(&listed());
    let top = bench.root().join("00000000000000ab-top");
    let other = "11111111-2222-3333-4444-555555555555";
    let cases = [
        format!("binspect top={} fs={FS} subvolume=@other\n", top.display()),
        format!(
            "binspect top={} fs={other} subvolume=@home\n",
            top.display()
        ),
        format!(
            "bcreate top={} fs={FS} subvolume=@other id=256 uuid={HOME} name=sysdeck-bak-20270115T080000Z-00000000000000ab\n",
            top.display()
        ),
        format!(
            "binspect top={}/elsewhere fs={FS} subvolume=@home\n",
            bench.root().display()
        ),
    ];
    for line in cases {
        let (status, reply, _) = bench.run(&["btrfs-snapshot"], &line);
        assert_eq!(
            (status, reply.as_str()),
            (Some(0), "ERR failed\n"),
            "{line}"
        );
    }
    assert!(bench.log().is_empty(), "{:?}", bench.log());
}

#[test]
fn a_snapshot_class_without_its_list_serves_nothing_and_the_others_are_not_served_here() {
    let bench = Bench::new(&listed());
    fs::remove_file(bench.path("volumes")).unwrap();
    let (status, reply, said) = bench.run(&["btrfs-snapshot"], "bours top=/x fs=y\n");
    assert_eq!((status, reply.as_str()), (Some(2), ""));
    assert!(said.contains("the list cannot be read"), "{said}");
    for class in ["snapshot", "mount", "zfs-snapshot", "zfs-mount", "btrfs"] {
        let (status, _, _) = bench.run(&[class], "x\n");
        assert_eq!(status, Some(2), "{class}");
    }
    assert!(bench.log().is_empty());
}
