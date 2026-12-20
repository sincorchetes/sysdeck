//! The program as systemd runs it: one end of a socket as standard input and output, and tools that
//! are scripts which write what they were asked to a log.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-run-zfs");
const SNAP: &str = "tank/home@sysdeck-bak-20270115T080000Z-00000000000000ab";
const NAME: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";

struct Bench {
    dir: TempDir,
}

impl Bench {
    fn new(datasets: &str) -> Self {
        let dir = TempDir::new("zfs-run-bin");
        for sub in ["bin", "mnt"] {
            fs::create_dir(dir.path().join(sub)).unwrap();
        }
        fs::write(dir.path().join("volumes"), datasets).unwrap();
        let bench = Self { dir };
        let log = bench.path("log");
        // `zfs list` answers with our snapshot; everything else only writes to the log.
        bench.tool(
            "zfs",
            &format!(
                "echo \"zfs $*\" >> {log}\n[ \"$1\" = list ] && printf '{SNAP}\\t77\\t00000000000000ab\\n'\nexit 0",
                log = log.display()
            ),
        );
        for name in ["mount", "umount"] {
            bench.tool(name, &format!("echo \"{name} $*\" >> {}", log.display()));
        }
        bench
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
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
            .args(["--mount-root", self.path("mnt").to_str().unwrap()])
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

#[test]
fn the_snapshot_class_lists_ours_and_says_what_it_served() {
    let bench = Bench::new("zfs:tank/home\n");
    let (status, reply, said) = bench.run(&["zfs-snapshot"], "zours dataset=tank/home\n");
    assert_eq!(status, Some(0), "{said}");
    assert_eq!(
        reply,
        format!("OK count=1\nSNAP dataset=tank/home name={NAME} guid=77\n")
    );
    assert_eq!(said.trim(), "served zours");
}

#[test]
fn the_snapshot_class_does_not_touch_a_dataset_that_is_not_in_its_list() {
    let bench = Bench::new("zfs:tank/home\nvg/data\n");
    let (status, reply, _) = bench.run(
        &["zfs-snapshot"],
        &format!("zcreate dataset=tank/other name={NAME}\n"),
    );
    assert_eq!((status, reply.as_str()), (Some(0), "ERR failed\n"));
    assert!(bench.log().is_empty(), "{:?}", bench.log());
}

#[test]
fn a_class_refuses_the_work_of_the_other_and_runs_no_command() {
    let bench = Bench::new("zfs:tank/home\n");
    let mount = format!(
        "zmount dataset=tank/home name={NAME} guid=77 at={}/00ab\n",
        bench.path("mnt").display()
    );
    let (status, reply, said) = bench.run(&["zfs-snapshot"], &mount);
    assert_eq!((status, reply.as_str()), (Some(1), "ERR failed\n"));
    assert!(said.contains("not a request of this class"), "{said}");
    let (status, reply, _) = bench.run(&["zfs-mount"], "zours dataset=tank/home\n");
    assert_eq!((status, reply.as_str()), (Some(1), "ERR failed\n"));
    assert!(bench.log().is_empty(), "{:?}", bench.log());
}

#[test]
fn the_mount_class_mounts_read_only_and_only_under_its_root() {
    let bench = Bench::new("");
    let at = bench.path("mnt").join("00ab");
    let line = format!(
        "zmount dataset=tank/home name={NAME} guid=77 at={}\n",
        at.display()
    );
    let (status, reply, said) = bench.run(&["zfs-mount"], &line);
    assert_eq!((status, reply.as_str()), (Some(0), "OK\n"), "{said}");
    let log = bench.log();
    assert_eq!(
        log[0],
        "zfs list -H -p -t snapshot -d 1 -o name,guid,org.sysdeck:backup tank/home"
    );
    assert_eq!(
        log[1],
        format!(
            "mount -t zfs -o ro,nosuid,nodev,noexec {SNAP} {}",
            at.display()
        )
    );
    let elsewhere = format!("zmount dataset=tank/home name={NAME} guid=77 at=/run/elsewhere\n");
    let (status, reply, _) = bench.run(&["zfs-mount"], &elsewhere);
    assert_eq!((status, reply.as_str()), (Some(0), "ERR failed\n"));
    let (status, reply, _) = bench.run(&["zfs-mount"], "zunmount at=/home\n");
    assert_eq!((status, reply.as_str()), (Some(0), "ERR failed\n"));
    assert_eq!(bench.log().len(), 2, "no other command: {:?}", bench.log());
}

#[test]
fn a_snapshot_class_without_its_list_serves_nothing() {
    let bench = Bench::new("zfs:tank/home\n");
    fs::remove_file(bench.path("volumes")).unwrap();
    let (status, reply, said) = bench.run(&["zfs-snapshot"], "zours dataset=tank/home\n");
    assert_eq!((status, reply.as_str()), (Some(2), ""));
    assert!(said.contains("the list cannot be read"), "{said}");
    assert!(bench.log().is_empty());
}

#[test]
fn the_classes_of_lvm_and_nonsense_are_not_served_here() {
    let bench = Bench::new("zfs:tank/home\n");
    for class in ["snapshot", "mount", "zfs"] {
        let (status, _, said) = bench.run(&[class], "list\n");
        assert_eq!(status, Some(2), "{class}: {said}");
    }
    assert!(bench.log().is_empty());
}
