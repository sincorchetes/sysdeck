#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use common::*;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-run");
const NO: [&str; 3] = ["", "", ""];

/// The program is run with one end of a socket as its standard input and output, as systemd does
/// with a unit that has `StandardInput=socket`; the other end is the client.
fn run(bench: &Bench, args: &[&str], request: &[u8]) -> (Option<i32>, String, String) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut child = Command::new(BIN)
        .args(args)
        .args([
            "--bin-dir",
            bench.bin().to_str().unwrap(),
            "--mount-root",
            bench.mount_root().to_str().unwrap(),
            "--volumes",
            bench.volumes_file().to_str().unwrap(),
        ])
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(
            server.try_clone().unwrap(),
        )))
        .stdout(Stdio::from(std::os::fd::OwnedFd::from(server)))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut client = client;
    // A program that refuses its arguments is gone before it reads: the write may find nobody.
    let _ = client.write_all(request);
    let _ = client.shutdown(std::net::Shutdown::Write);
    let mut reply = String::new();
    // Closing with an unread request makes the peer see a reset, which is not what is tested.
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

#[test]
fn the_snapshot_class_lists_what_lvs_says_and_ends() {
    let bench = Bench::new();
    bench.program(
        "lvs",
        &row(SNAP, 7, "sri-a-s---", "data", "", NO, "sysdeck_backup"),
        0,
    );
    let (status, reply, said) = run(&bench, &["snapshot"], b"list\n");
    assert_eq!(status, Some(0), "{said}");
    assert!(
        reply.starts_with("OK count=1\nSEEN vg=vg0 lv=sysdeck-bak-"),
        "{reply}"
    );
    assert!(reply.contains("tagged=1 mount=-"), "{reply}");
    assert_eq!(said.trim(), "served list");
}

#[test]
fn a_class_refuses_the_work_of_the_other_and_runs_no_command() {
    let bench = Bench::new();
    let mount = format!(
        "mount vg=vg0 name={SNAP} uuid={} fs=xfs at={}/00000000000000ab\n",
        uuid(7),
        bench.mount_root().display()
    );
    let (status, reply, said) = run(&bench, &["snapshot"], mount.as_bytes());
    assert_eq!((status, reply.as_str()), (Some(1), "ERR failed\n"));
    assert!(said.contains("not a request of this class"), "{said}");
    assert!(
        bench.log().is_empty(),
        "a command was run: {:?}",
        bench.log()
    );
    let (status, reply, _) = run(&bench, &["mount"], b"list\n");
    assert_eq!((status, reply.as_str()), (Some(1), "ERR failed\n"));
    let (_, _, _) = run(&bench, &["mount"], b"remove vg=vg0 name=x uuid=1\n");
    assert!(bench.log().is_empty(), "{:?}", bench.log());
}

#[test]
fn the_mount_class_mounts_with_options_of_its_own_and_only_under_its_root() {
    let bench = Bench::new();
    bench.program(
        "lvs",
        &row(SNAP, 7, "sri-a-s---", "data", "", NO, "sysdeck_backup"),
        0,
    );
    bench.program("blkid", "xfs\n", 0);
    let at = bench.mount_root().join("00000000000000ab");
    let line = format!(
        "mount vg=vg0 name={SNAP} uuid={} fs=xfs at={}\n",
        uuid(7),
        at.display()
    );
    let (status, reply, said) = run(&bench, &["mount"], line.as_bytes());
    assert_eq!((status, reply.as_str()), (Some(0), "OK\n"), "{said}");
    let log = bench.log();
    let mounted = log.iter().find(|l| l.starts_with("mount ")).unwrap();
    assert!(
        mounted.contains("-o ro,nouuid,norecovery,nosuid,nodev,noexec "),
        "{mounted}"
    );
    let elsewhere = format!(
        "mount vg=vg0 name={SNAP} uuid={} fs=xfs at=/run/elsewhere\n",
        uuid(7)
    );
    let before = bench.log().len();
    let (status, reply, _) = run(&bench, &["mount"], elsewhere.as_bytes());
    assert_eq!(
        (status, reply.as_str()),
        (Some(0), "ERR failed\n"),
        "refused by the runner, not by the wire"
    );
    assert!(
        bench
            .log()
            .iter()
            .skip(before)
            .all(|l| !l.starts_with("mount ")),
        "{:?}",
        bench.log()
    );
}

#[test]
fn no_class_a_bad_option_or_no_connection_is_an_error_of_the_program() {
    let bench = Bench::new();
    let (status, reply, said) = run(&bench, &["nonsense"], b"list\n");
    assert_eq!(status, Some(2), "{said}");
    assert_eq!(reply, "");
    let (status, ..) = run(&bench, &["snapshot", "--frobnicate", "1"], b"list\n");
    assert_eq!(status, Some(2));
    let out = Command::new(BIN)
        .arg("snapshot")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "a standard input that is not a socket"
    );
}

#[test]
fn the_snapshot_class_refuses_a_volume_that_is_not_on_the_list_and_runs_no_command() {
    let bench = Bench::new();
    bench.volumes("vg0/home\n");
    let line = format!("inspect vg=vg0 lv=data uuid={}\n", uuid(1));
    let (status, reply, said) = run(&bench, &["snapshot"], line.as_bytes());
    assert_eq!(
        (status, reply.as_str()),
        (Some(0), "ERR failed\n"),
        "{said}"
    );
    assert!(bench.log().is_empty(), "{:?}", bench.log());
    bench.volumes("vg0/data\n");
    bench.program("lvs", &row("data", 1, "owi-aos---", "", "", NO, ""), 0);
    bench.program("vgs", "9\n", 0);
    bench.program("blkid", "xfs\n", 0);
    let (status, reply, said) = run(&bench, &["snapshot"], line.as_bytes());
    assert_eq!(status, Some(0), "{said}");
    assert!(reply.starts_with("OK vg=vg0 lv=data"), "{reply}");
}

#[test]
fn a_snapshot_class_without_its_list_serves_nothing() {
    let bench = Bench::new();
    bench.volumes("vg0/data\nvg0/data\n");
    let (status, reply, said) = run(&bench, &["snapshot"], b"list\n");
    assert_eq!((status, reply.as_str()), (Some(2), ""), "{said}");
    assert!(
        said.contains("the list of volumes cannot be read"),
        "{said}"
    );
    std::fs::remove_file(bench.volumes_file()).unwrap();
    let (status, ..) = run(&bench, &["snapshot"], b"list\n");
    assert_eq!(status, Some(2));
    let out = Command::new(BIN)
        .args(["snapshot", "--bin-dir", bench.bin().to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "and without being told where it is"
    );
    // The mount class has no list and needs none.
    let (status, reply, _) = run(
        &bench,
        &["mount"],
        b"unmount at=/run/sysdeck-backup-mnt/x\n",
    );
    assert_eq!(status, Some(0));
    assert_eq!(
        reply, "ERR failed\n",
        "refused by the runner, which only unmounts under its own root"
    );
}
