//! The program as it is run: what it does with its line, what it says and the code it ends with.
//! `run` is given a machine in a folder and a stand-in for `systemd-tmpfiles`.

#![allow(clippy::unwrap_used)]

mod common;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use common::Rig;
use sysdeck_grant::{FAILED, Grant, run};
use sysdeck_testutil::{TempDir, write_executable};

fn go(rig: &Rig, is_root: bool, words: &[&str]) -> (u8, String, String) {
    let args: Vec<OsString> = words.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, rig.layout.clone(), is_root, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// A program in the place of `systemd-tmpfiles` that ends with `code`.
fn program(dir: &TempDir, code: u8) -> String {
    let path: PathBuf = dir.path().join(format!("tmpfiles-{code}"));
    write_executable(&path, &format!("#!/bin/sh\necho no >&2\nexit {code}\n"));
    path.to_str().unwrap().to_owned()
}

#[test]
fn list_says_each_grant_and_needs_no_root() {
    let rig = Rig::fresh();
    let (code, out, err) = go(&rig, false, &["list"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        "groupd    off\nrepod     off\nnetd      off\nselinuxd  off\nsysctld   off\nlogindd   off\n\
         powerd    off\nfand      off\ngpud      off\n"
    );
}

/// A program in the place of `udevadm` that writes down what it was asked and ends with `code`.
fn udevadm(dir: &TempDir, code: u8) -> (String, PathBuf) {
    let path = dir.path().join(format!("udevadm-{code}"));
    let said = dir.path().join(format!("udevadm-{code}.said"));
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> {}\nexit {code}\n",
        said.display()
    );
    write_executable(&path, &script);
    (path.to_str().unwrap().to_owned(), said)
}

#[test]
fn a_grant_of_devices_is_given_and_taken_away_and_udev_runs_its_rules_again() {
    let rig = Rig::fresh();
    let dir = TempDir::new("grant-udevadm");
    let tmpfiles = program(&dir, 0);
    let (udev, said) = udevadm(&dir, 0);
    let line = |verb| {
        let words = [
            verb,
            "gpud",
            "--systemd-tmpfiles",
            &tmpfiles,
            "--udevadm",
            &udev,
        ];
        go(&rig, true, &words)
    };
    let (code, _, err) = line("enable");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        rig.exists(&rig.applied(Grant::Gpud)),
        "the sign that it is on"
    );
    let (code, _, err) = line("disable");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(!rig.exists(&rig.applied(Grant::Gpud)));
    let asked = fs::read_to_string(said).unwrap();
    let once = "trigger --action=change --settle --subsystem-match=hwmon\n";
    assert_eq!(asked, once.repeat(2));
}

#[test]
fn a_udev_that_fails_is_said_and_the_grant_stays_as_it_was_made() {
    let rig = Rig::fresh();
    let dir = TempDir::new("grant-udevadm-fails");
    let tmpfiles = program(&dir, 0);
    let (udev, _) = udevadm(&dir, 1);
    let words = [
        "enable",
        "fand",
        "--systemd-tmpfiles",
        &tmpfiles,
        "--udevadm",
        &udev,
    ];
    let (code, _, err) = go(&rig, true, &words);
    assert_eq!(code, FAILED);
    assert!(err.contains("at the next boot"), "{err}");
    assert!(rig.exists(&rig.applied(Grant::Fand)));
}

#[test]
fn a_grant_from_before_is_listed_with_what_to_do_about_it() {
    let rig = Rig::given_at_install();
    let (code, out, _) = go(&rig, false, &["list"]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with(
            "groupd    on, from before\n          (given by a package before this one: enable \
             groupd keeps it at every boot, disable groupd takes it away)\nrepod     off\n"
        ),
        "{out}"
    );
}

#[test]
fn a_grant_that_cannot_be_read_is_said_and_the_rest_is_listed() {
    let rig = Rig::fresh();
    let source = rig.layout.source(Grant::Repod);
    rig.put(source.to_str().unwrap(), 0o666, "");
    let (code, out, err) = go(&rig, false, &["list"]);
    assert_eq!(code, FAILED);
    assert_eq!(out.lines().count(), 8, "{out}");
    assert!(err.starts_with("sysdeck-grant: repod: "), "{err}");
    assert!(err.contains("not root's alone"), "{err}");
}

#[test]
fn only_root_gives_and_takes_away() {
    let rig = Rig::fresh();
    for verb in ["enable", "disable"] {
        let (code, out, err) = go(&rig, false, &[verb, "groupd"]);
        assert_eq!((code, out.as_str()), (FAILED, ""));
        assert_eq!(err, "sysdeck-grant: enable and disable are for root\n");
    }
    assert!(!rig.exists("/var/lib/sysdeck"));
}

#[test]
fn enable_and_disable_say_what_they_did_and_end_with_zero() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    let dir = TempDir::new("grant-run");
    let tmpfiles = program(&dir, 0);
    let (code, out, err) = go(
        &rig,
        true,
        &["enable", "groupd", "--systemd-tmpfiles", &tmpfiles],
    );
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "groupd: on (paths written down as they were: 2)\n");
    assert!(go(&rig, false, &["list"]).1.starts_with("groupd    on\n"));

    let (code, out, err) = go(&rig, true, &["disable", "groupd"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        "groupd: off (paths put back as they were: 2; taken back to root's group: 0)\n"
    );
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));
}

#[test]
fn a_tmpfiles_that_fails_or_is_not_there_ends_with_one_and_gives_nothing() {
    let rig = Rig::fresh();
    let dir = TempDir::new("grant-run");
    let failing = program(&dir, 65);
    let (code, out, err) = go(
        &rig,
        true,
        &["enable", "groupd", "--systemd-tmpfiles", &failing],
    );
    assert_eq!((code, out.as_str()), (FAILED, ""));
    assert_eq!(
        err,
        "sysdeck-grant: groupd: systemd-tmpfiles did not apply the rules (it said: no): the \
         grant was taken away again\n"
    );
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));

    let missing = dir.path().join("none");
    let (code, _, err) = go(
        &rig,
        true,
        &[
            "enable",
            "groupd",
            "--systemd-tmpfiles",
            missing.to_str().unwrap(),
        ],
    );
    assert_eq!(code, FAILED);
    assert_eq!(
        err,
        "sysdeck-grant: groupd: systemd-tmpfiles was not found: say where with \
         --systemd-tmpfiles\n"
    );
    assert!(!rig.exists(&rig.record(Grant::Groupd)));
}

#[test]
fn a_path_that_could_not_be_put_back_is_named_and_the_run_ends_with_one() {
    let rig = Rig::fresh();
    rig.put("/etc/gshadow", 0o640, "");
    let dir = TempDir::new("grant-run");
    let tmpfiles = program(&dir, 0);
    go(
        &rig,
        true,
        &["enable", "groupd", "--systemd-tmpfiles", &tmpfiles],
    );
    fs::remove_file(rig.at("/etc/gshadow")).unwrap();
    symlink(dir.path(), rig.at("/etc/gshadow")).unwrap();
    let (code, out, err) = go(&rig, true, &["disable", "groupd"]);
    assert_eq!(code, FAILED);
    assert_eq!(
        out,
        "groupd: off (paths put back as they were: 1; taken back to root's group: 0)\n"
    );
    assert_eq!(
        err,
        "sysdeck-grant: groupd: /etc/gshadow could not be put back: look at it by hand\n"
    );
    let (code, _, err) = go(&rig, true, &["disable", "netd", "--grants", "/none"]);
    assert_eq!(code, FAILED);
    assert!(
        err.starts_with("sysdeck-grant: netd: /none/netd.conf: "),
        "{err}"
    );
}

#[test]
fn the_options_say_where_the_rules_are_and_where_they_go() {
    let rig = Rig::fresh();
    let dir = TempDir::new("grant-run");
    let tmpfiles = program(&dir, 0);
    let source = rig.layout.source(Grant::Groupd);
    let text = fs::read_to_string(rig.at(source.to_str().unwrap())).unwrap();
    rig.put("/opt/grants/groupd.conf", 0o644, &text);
    fs::remove_file(rig.at(source.to_str().unwrap())).unwrap();
    let line = [
        "enable",
        "groupd",
        "--grants",
        "/opt/grants",
        "--tmpfiles-dir",
        "/etc/other.d",
        "--systemd-tmpfiles",
        &tmpfiles,
    ];
    let (code, _, err) = go(&rig, true, &line);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(rig.exists("/etc/other.d/sysdeck-groupd.conf"));
    assert!(!rig.exists(&rig.applied(Grant::Groupd)));
}

#[test]
fn a_line_that_is_not_one_ends_with_two_and_help_with_zero() {
    let rig = Rig::fresh();
    for line in [
        &[][..],
        &["status"],
        &["enable", "ufwd"],
        &["list", "--root", "/"],
    ] {
        assert_eq!(go(&rig, true, line).0, 2, "{line:?}");
    }
    let (code, out, err) = go(&rig, true, &["list", "--grants", "grants"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert_eq!(
        err,
        "sysdeck-grant: a folder or a program is given by its full path\n"
    );
    assert_eq!(go(&rig, false, &["--help"]).0, 0);
    assert_eq!(go(&rig, false, &["--version"]).0, 0);
}
