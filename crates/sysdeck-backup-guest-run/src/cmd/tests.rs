#![allow(clippy::unwrap_used)]

//! The three commands, with a fake libvirt, folders of the test and a real unix socket.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;

use sysdeck_backup_guest::render_profile;
use sysdeck_backup_snap::RunId;

use super::*;
use crate::{
    journal::Journal,
    pass::tests::{ABORT, Rig, disk_of, domain_xml, frozen_now, rig, uuid, wanted},
};

const FREEZE: &str = "freeze 0000000000000007 vg0/vms\n";
const POLKIT_IS_ASKED: &str = "access_drivers = [ \"polkit\" ]\n";

/// The paths of a test: a socket in a folder that only we can write in, the folders of the unit that
/// the rig made, and the two files of root.
struct Home {
    paths: Paths,
    _socket_dir: sysdeck_testutil::TempDir,
    _listener: UnixListener,
    _files: sysdeck_testutil::TempDir,
}

fn home(rig: &Rig) -> Home {
    let socket_dir = sysdeck_testutil::TempDir::new("guest-run-cmd-socket");
    fs::set_permissions(socket_dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let socket = socket_dir.path().join("s.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let files = sysdeck_testutil::TempDir::new("guest-run-cmd-files");
    fs::write(files.path().join("volumes"), "vg0/vms /var/lib/libvirt\n").unwrap();
    fs::write(files.path().join("libvirtd.conf"), POLKIT_IS_ASKED).unwrap();
    Home {
        paths: Paths {
            socket,
            folder_owner: rustix::process::geteuid().as_raw(),
            volumes: files.path().join("volumes"),
            guests: files.path().join("guests"),
            runtime: rig.runtime.path().to_owned(),
            state: rig.state.path().to_owned(),
            libvirt: Some(files.path().to_owned()),
        },
        _socket_dir: socket_dir,
        _listener: listener,
        _files: files,
    }
}

/// What the unit said to a client that sent `line`, and what the process answered.
fn ask(rig: &Rig, home: &Home, line: &str) -> (String, u8) {
    let (server, mut client) = UnixStream::pair().unwrap();
    client.write_all(line.as_bytes()).unwrap();
    if line.is_empty() {
        client.shutdown(std::net::Shutdown::Write).unwrap();
    }
    let code = serve_one(server, &home.paths, &rig.libvirt, &rig.host);
    let mut said = String::new();
    // A server that turned the client away may have closed with the line unread: a reset says nothing.
    let _ = BufReader::new(client).read_line(&mut said);
    (said, code)
}

#[test]
fn a_request_is_served_with_the_files_of_root() {
    let rig = rig(1);
    let home = home(&rig);
    assert_eq!(ask(&rig, &home, FREEZE), ("nothing\n".to_owned(), DONE));
}

#[test]
fn where_libvirt_does_not_ask_polkit_nothing_is_served_and_libvirt_is_not_touched() {
    for config in [None, Some("access_drivers = [ \"none\" ]\n")] {
        let rig = rig(1);
        let home = home(&rig);
        fs::write(&home.paths.guests, render_profile(&[wanted(0, ABORT)])).unwrap();
        let file = home.paths.libvirt.clone().unwrap().join("libvirtd.conf");
        match config {
            Some(text) => fs::write(&file, text).unwrap(),
            None => fs::remove_file(&file).unwrap(),
        }
        assert_eq!(ask(&rig, &home, FREEZE), (String::new(), REFUSED));
        assert!(rig.libvirt.calls().is_empty(), "{config:?}");
    }
}

#[test]
fn the_check_alone_says_what_the_configuration_of_libvirt_says() {
    let folder = sysdeck_testutil::TempDir::new("guest-run-cmd-check");
    assert_eq!(check_libvirt(Some(folder.path())), REFUSED, "no file");
    // The split daemons only, as AlmaLinux ships them.
    fs::write(folder.path().join("virtqemud.conf"), POLKIT_IS_ASKED).unwrap();
    assert_eq!(check_libvirt(Some(folder.path())), DONE);
    fs::write(
        folder.path().join("libvirtd.conf"),
        "access_drivers = [ \"none\" ]\n",
    )
    .unwrap();
    assert_eq!(check_libvirt(Some(folder.path())), REFUSED, "one of two");
    assert_eq!(check_libvirt(None), DONE, "the unit says so");
}

#[test]
fn a_unit_that_was_told_that_libvirt_asks_polkit_does_not_look_for_its_configuration() {
    let rig = rig(1);
    let mut home = home(&rig);
    fs::remove_file(home.paths.libvirt.take().unwrap().join("libvirtd.conf")).unwrap();
    assert_eq!(ask(&rig, &home, FREEZE), ("nothing\n".to_owned(), DONE));
}

#[test]
fn a_profile_that_cannot_be_read_refuses_the_request() {
    let rig = rig(1);
    let home = home(&rig);
    fs::write(&home.paths.guests, "garbage\n").unwrap();
    assert_eq!(
        ask(&rig, &home, FREEZE),
        ("refused profile\n".to_owned(), DONE)
    );
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn a_volume_that_root_did_not_list_is_refused_and_so_are_all_when_the_list_is_gone() {
    let rig = rig(1);
    let home = home(&rig);
    let other = "freeze 0000000000000007 vg0/other\n";
    assert_eq!(ask(&rig, &home, other).0, "refused volume\n");
    fs::remove_file(&home.paths.volumes).unwrap();
    assert_eq!(ask(&rig, &home, FREEZE).0, "refused volume\n");
}

#[test]
fn a_machine_of_the_profile_is_frozen_and_waits_for_the_thaw() {
    let rig = rig(1);
    let home = home(&rig);
    fs::write(&home.paths.guests, render_profile(&[wanted(0, ABORT)])).unwrap();
    let (server, mut client) = UnixStream::pair().unwrap();
    client.write_all(FREEZE.as_bytes()).unwrap();
    let thawing = {
        let mut client = client.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut said = String::new();
            let mut reader = BufReader::new(client.try_clone().unwrap());
            reader.read_line(&mut said).unwrap();
            client.write_all(b"thaw\n").unwrap();
            let mut last = String::new();
            reader.read_line(&mut last).unwrap();
            (said, last)
        })
    };
    assert_eq!(
        serve_one(server, &home.paths, &rig.libvirt, &rig.host),
        DONE
    );
    assert_eq!(
        thawing.join().unwrap(),
        ("ready 1\n".to_owned(), "thawed\n".to_owned())
    );
    assert!(frozen_now(&rig).is_empty());
    drop(client);
}

#[test]
fn a_socket_in_a_folder_that_others_can_write_in_serves_nobody() {
    let rig = rig(1);
    let home = home(&rig);
    let folder = home.paths.socket.parent().unwrap();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o777)).unwrap();
    let (said, code) = ask(&rig, &home, FREEZE);
    assert_eq!((said.as_str(), code), ("", FAILED));
}

#[test]
fn folders_that_are_not_the_units_serve_nobody() {
    let rig = rig(1);
    let mut home = home(&rig);
    home.paths.runtime = home.paths.runtime.join("none");
    assert_eq!(ask(&rig, &home, FREEZE), (String::new(), FAILED));
    let mut home = self::home(&rig);
    home.paths.state = home.paths.state.join("none");
    assert_eq!(ask(&rig, &home, FREEZE), (String::new(), FAILED));
}

#[test]
fn a_client_that_goes_before_it_asks_is_a_failure_and_nothing_is_done() {
    let rig = rig(1);
    let home = home(&rig);
    assert_eq!(ask(&rig, &home, ""), (String::new(), FAILED));
    assert!(rig.libvirt.calls().is_empty());
}

#[test]
fn the_sweep_thaws_what_a_dead_run_left_and_says_it_is_clean() {
    let rig = rig(1);
    let home = home(&rig);
    rig.libvirt.freeze_guest(uuid(0)).unwrap();
    Journal::new(&rig.runtime_dir, RunId::new(1))
        .record(&[uuid(0)])
        .unwrap();
    assert_eq!(sweep_now(&home.paths, &rig.libvirt), DONE);
    assert!(frozen_now(&rig).is_empty());
    assert_eq!(sweep_now(&home.paths, &rig.libvirt), DONE, "and again");
}

#[test]
fn a_sweep_that_leaves_a_machine_frozen_says_so_in_its_code() {
    let rig = rig(1);
    let home = home(&rig);
    rig.libvirt.freeze_guest(uuid(0)).unwrap();
    rig.libvirt
        .fail_thaw(uuid(0), &[sysdeck_libvirt::HvError::TimedOut]);
    Journal::new(&rig.runtime_dir, RunId::new(1))
        .record(&[uuid(0)])
        .unwrap();
    assert_eq!(sweep_now(&home.paths, &rig.libvirt), FAILED);
    assert_eq!(frozen_now(&rig), [uuid(0)]);
    assert_eq!(
        sweep_now(&home.paths, &rig.libvirt),
        DONE,
        "the next one finishes it"
    );
}

#[test]
fn a_sweep_with_no_folder_is_a_failure() {
    let rig = rig(1);
    let mut home = home(&rig);
    home.paths.runtime = home.paths.runtime.join("none");
    assert_eq!(sweep_now(&home.paths, &rig.libvirt), FAILED);
}

#[test]
fn the_pin_is_the_one_of_the_inactive_disks_in_the_form_of_the_profile() {
    let rig = rig(1);
    let mut out = Vec::new();
    assert_eq!(pin_of(&rig.libvirt, uuid(0), &mut out), DONE);
    let expected = DiskPin::of(&guest_disks(&domain_xml(&disk_of(0))).unwrap());
    assert_eq!(String::from_utf8(out).unwrap(), format!("{expected}\n"));
    assert_eq!(rig.libvirt.calls().len(), 0, "nothing was frozen or thawed");
}

#[test]
fn a_machine_that_is_not_there_or_has_no_readable_disks_has_no_pin() {
    let rig = rig(1);
    let mut out = Vec::new();
    assert_eq!(pin_of(&rig.libvirt, uuid(5), &mut out), REFUSED);
    assert!(out.is_empty());
    let mut world = sysdeck_libvirt::World::sample(1);
    world.domains[0].xml_inactive = b"<<<".to_vec();
    rig.libvirt.inner.set_world(world);
    assert_eq!(pin_of(&rig.libvirt, uuid(0), &mut out), REFUSED);
    assert!(out.is_empty());
}

#[test]
fn a_pin_that_cannot_be_written_is_a_failure() {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let rig = rig(1);
    assert_eq!(pin_of(&rig.libvirt, uuid(0), &mut Full), FAILED);
}
