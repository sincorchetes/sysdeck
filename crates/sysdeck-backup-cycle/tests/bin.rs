#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use common::*;
use sysdeck_backup_snap::*;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-cycle");

fn options(world: &World) -> Vec<String> {
    let p = &world.paths;
    [
        ("--state-dir", &p.state_dir),
        ("--mount-root", &p.mount_root),
        ("--snapshot-socket", &p.snapshot_socket),
        ("--mount-socket", &p.mount_socket),
        ("--history", &p.history),
        ("--volumes", &p.volumes),
    ]
    .into_iter()
    .flat_map(|(flag, path)| [flag.to_owned(), path.display().to_string()])
    .collect()
}

/// The program with one end of a socket as its standard input and output, as systemd does.
fn serve(world: &World, request: &[u8]) -> (Option<i32>, String, String) {
    serve_with(world, request, &[])
}

fn serve_with(world: &World, request: &[u8], extra: &[String]) -> (Option<i32>, String, String) {
    let (mut client, server) = UnixStream::pair().unwrap();
    let mut child = Command::new(BIN)
        .args(options(world))
        .args(extra)
        .stdin(Stdio::from(OwnedFd::from(server.try_clone().unwrap())))
        .stdout(Stdio::from(OwnedFd::from(server)))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = client.write_all(request);
    // A client that has said all it will say: the program does not wait out its 30 seconds.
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

#[test]
fn a_run_on_a_connection_says_its_id_and_how_it_ended_and_leaves_nothing() {
    let world = World::new("vg0/data\n");
    let (status, reply, said) = serve(&world, b"cycle vg=vg0 lv=data\n");
    let lines: Vec<&str> = reply.lines().collect();
    assert_eq!(status, Some(0), "{said}");
    assert_eq!(lines.len(), 2, "{reply}");
    let id = lines[0].strip_prefix("OK run=").unwrap();
    assert!(RunId::parse(id).is_ok(), "{}", lines[0]);
    assert_eq!(lines[1], "END state=done copied=0");
    assert!(said.contains(&format!("run {id} ended Done")), "{said}");
    assert_eq!(world.leftovers(), (vec![], vec![]));
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn two_runs_have_two_different_ids_that_nobody_chose() {
    let world = World::new("vg0/data\n");
    let first = serve(&world, b"cycle vg=vg0 lv=data\n").1;
    let second = serve(&world, b"cycle vg=vg0 lv=data\n").1;
    assert_ne!(first.lines().next(), second.lines().next());
}

#[test]
fn what_is_not_a_request_or_is_not_on_the_list_is_refused() {
    let world = World::new("vg0/data\n");
    for bad in [
        &b"cycle vg=vg0 lv=data x=1\n"[..],
        b"cycle vg=vg0\n",
        b"run vg=vg0 lv=data\n",
        b"cycle vg=vg0 lv=data",
        b"\n",
        b"",
        b"cycle vg=vg0 lv=d\xffta\n",
    ] {
        let (status, reply, said) = serve(&world, bad);
        assert_eq!(
            (status, reply.as_str()),
            (Some(1), "ERR refused\n"),
            "{bad:?}: {said}"
        );
    }
    let (status, reply, _) = serve(&world, b"cycle vg=vg0 lv=home\n");
    assert_eq!((status, reply.as_str()), (Some(1), "ERR refused\n"));
    assert_eq!(world.calls(), 0, "no class was called for any of them");
}

#[test]
fn a_flood_on_the_connection_is_not_read_past_a_line() {
    let world = World::new("vg0/data\n");
    let (status, reply, _) = serve(&world, &vec![b'a'; 100_000]);
    assert_eq!((status, reply.as_str()), (Some(1), "ERR refused\n"));
}

#[test]
fn the_sweep_takes_what_a_dead_run_left_and_says_how_much_and_nothing_else() {
    let world = World::new("vg0/data\n");
    let mount = world.mount_of(0xab);
    world.fake.lock().unwrap().seed(SNAP, true, Some(&mount));
    let out = Command::new(BIN)
        .arg("sweep")
        .args(options(&world))
        .output()
        .unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(
        said.trim(),
        "sweep: removed=1 unmounted=1 kept=0 failed=0 lookalikes=0 journals=0"
    );
    assert_eq!(world.leftovers(), (vec![], vec![]));
    let silent = World::silent("vg0/data\n");
    let out = Command::new(BIN)
        .arg("sweep")
        .args(options(&silent))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("nothing was touched")
    );
}

#[test]
fn a_bad_option_or_no_connection_is_an_error_of_the_program() {
    let world = World::new("vg0/data\n");
    let out = Command::new(BIN)
        .args(["--frobnicate", "1"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(BIN).args(["--state-dir"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(BIN)
        .args(options(&world))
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
fn the_snapshot_is_named_with_the_time_of_the_run_and_not_with_a_made_up_one() {
    let world = World::new("vg0/data\n");
    // A snapshot that cannot be removed stays, and its name says when the run was made.
    world
        .fake
        .lock()
        .unwrap()
        .fail(Step::Remove, RunnerError::Busy);
    let (status, reply, _) = serve(&world, b"cycle vg=vg0 lv=data\n");
    assert_eq!(status, Some(1), "{reply}");
    let (snaps, _) = world.leftovers();
    assert_eq!(snaps.len(), 1, "{snaps:?}");
    let name = SnapshotName::parse(&snaps[0]).unwrap();
    let stamp = &name.as_str()["sysdeck-bak-".len()..][..16];
    let year: u32 = stamp[..4].parse().unwrap();
    assert!(year >= 2026, "a run of today is not of {year} ({stamp})");
    assert_ne!(
        &stamp[9..15],
        "000000",
        "nor of the midnight of its day: {stamp}"
    );
}

#[test]
fn with_a_capture_socket_the_copy_is_asked_of_that_class_and_its_receipt_ends_the_run() {
    use std::os::unix::net::UnixListener;
    let world = World::new("vg0/data\n");
    let dir = sysdeck_testutil::TempDir::new("cycle-capture");
    let socket = dir.path().join("capture.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let id = "cd".repeat(32);
    let class = std::thread::spawn({
        let id = id.clone();
        move || {
            let (mut stream, _) = listener.accept().unwrap();
            let line = sysdeck_backup_wire::read_line(&stream).unwrap();
            stream
                .write_all(format!("OK snapshot={id}\n").as_bytes())
                .unwrap();
            line
        }
    });
    let extra = ["--capture".to_owned(), socket.display().to_string()];
    let (status, reply, said) = serve_with(&world, b"cycle vg=vg0 lv=data\n", &extra);
    let lines: Vec<&str> = reply.lines().collect();
    assert_eq!(status, Some(0), "{said}");
    let run = lines[0].strip_prefix("OK run=").unwrap();
    assert_eq!(
        lines[1],
        format!("END state=done copied=1 snapshot={id}"),
        "{said}"
    );
    assert_eq!(
        class.join().unwrap(),
        format!("capture run={run} vg=vg0 lv=data")
    );
    assert_eq!(world.leftovers(), (vec![], vec![]));
    let record = sysdeck_backup_state::read(&world.paths.history, &name("vg0"), &name("data"));
    assert!(
        record.unwrap().is_some_and(|s| s.ok.is_some()),
        "the run left its record"
    );
}

#[test]
fn a_capture_class_that_is_not_there_makes_the_run_fail_and_give_everything_back() {
    let world = World::new("vg0/data\n");
    let dir = sysdeck_testutil::TempDir::new("cycle-nocapture");
    let extra = [
        "--capture".to_owned(),
        dir.path().join("none.sock").display().to_string(),
    ];
    let (status, reply, said) = serve_with(&world, b"cycle vg=vg0 lv=data\n", &extra);
    assert_eq!(status, Some(1), "{said}");
    assert!(reply.ends_with("END state=aborted copied=0\n"), "{reply}");
    assert_eq!(world.leftovers(), (vec![], vec![]));
}
