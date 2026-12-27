#![allow(clippy::unwrap_used)]

use std::ffi::OsString;

use sysdeck_cli::Parsed;

use super::*;

fn parsed(options: &[(&'static str, &str)], rest: &[&str]) -> Parsed<'static> {
    Parsed {
        given: options
            .iter()
            .map(|(long, value)| (*long, Some((*value).to_owned())))
            .collect(),
        rest: rest.iter().map(OsString::from).collect(),
    }
}

const LVM: &[Class] = &[Class::Snapshot, Class::Mount];

#[test]
fn the_defaults_are_the_ones_of_the_units() {
    let line = RunLine::from_parsed(&parsed(&[], &["snapshot"]), LVM).unwrap();
    assert_eq!(line.class, Class::Snapshot);
    assert_eq!(
        line.bin_dirs,
        ToolDirs::one(Path::new("/run/current-system/sw/bin"))
    );
    assert_eq!(line.mount_root, PathBuf::from("/run/sysdeck-backup-mnt"));
    assert_eq!(line.volumes, None);
}

#[test]
fn each_option_is_its_own_field() {
    let given = [("bin-dir", "/b"), ("mount-root", "/m"), ("volumes", "/v")];
    let line = RunLine::from_parsed(&parsed(&given, &["mount"]), LVM).unwrap();
    assert_eq!(line.bin_dirs, ToolDirs::one(Path::new("/b")));
    assert_eq!(line.mount_root, PathBuf::from("/m"));
    assert_eq!(line.volumes, Some(PathBuf::from("/v")));
}

#[test]
fn the_last_value_of_an_option_given_twice_wins() {
    let given = [("bin-dir", "/first"), ("bin-dir", "/second")];
    let line = RunLine::from_parsed(&parsed(&given, &["mount"]), LVM).unwrap();
    assert_eq!(line.bin_dirs, ToolDirs::one(Path::new("/second")));
}

#[test]
fn only_a_class_of_the_program_is_served() {
    for other in [
        "zfs-snapshot",
        "zfs-mount",
        "btrfs-snapshot",
        "btrfs-mount",
        "",
        "zfs",
        "btrfs",
    ] {
        assert!(
            RunLine::from_parsed(&parsed(&[], &[other]), LVM).is_err(),
            "{other:?}"
        );
    }
    assert!(RunLine::from_parsed(&parsed(&[], &["zfs-mount"]), &[Class::ZfsMount]).is_ok());
}

#[test]
fn one_class_and_no_more() {
    assert!(RunLine::from_parsed(&parsed(&[], &[]), LVM).is_err());
    assert!(RunLine::from_parsed(&parsed(&[], &["snapshot", "mount"]), LVM).is_err());
}

#[test]
fn a_class_that_is_not_text_is_refused() {
    use std::os::unix::ffi::OsStringExt;
    let bytes = Parsed {
        given: Vec::new(),
        rest: vec![OsString::from_vec(vec![0xff, 0xfe])],
    };
    assert!(RunLine::from_parsed(&bytes, LVM).is_err());
}

fn spec() -> sysdeck_cli::Spec<'static> {
    sysdeck_cli::Spec {
        name: "sysdeck-backup-run",
        about: "About.",
        usage: SYNOPSIS,
        options: OPTIONS,
        rest: sysdeck_cli::Rest::Collect,
        words: sysdeck_cli::Words::EN,
        version: sysdeck_cli::Version::HERE,
    }
}

fn read(args: &[&str]) -> (Result<RunLine, u8>, String, String) {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let line = RunLine::read(&spec(), LVM, &args, &mut out, &mut err);
    (
        line,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn the_line_of_a_unit_is_read() {
    let (line, out, err) = read(&["snapshot", "--bin-dir", "/t", "--volumes", "/etc/v"]);
    let line = line.unwrap();
    assert_eq!(line.class, Class::Snapshot);
    assert_eq!(line.bin_dirs, ToolDirs::one(Path::new("/t")));
    assert_eq!(line.volumes, Some(PathBuf::from("/etc/v")));
    assert!(out.is_empty() && err.is_empty());
}

#[test]
fn the_help_and_the_version_end_with_zero_and_say_it_on_the_output() {
    let (line, out, err) = read(&["-h"]);
    assert_eq!(line, Err(0));
    assert!(
        out.contains("--bin-dir") && out.contains("--volumes"),
        "{out}"
    );
    assert!(err.is_empty());
    let (line, out, _) = read(&["--version"]);
    assert_eq!(line, Err(0));
    assert!(out.starts_with("sysdeck-backup-run "), "{out}");
}

#[test]
fn what_is_wrong_ends_with_two_and_says_why() {
    for args in [
        &["--nope", "snapshot"][..],
        &["snapshot", "--bin-dir"],
        &["zfs-mount"],
        &[],
    ] {
        let (line, out, err) = read(args);
        assert_eq!(line, Err(2), "{args:?}");
        assert!(out.is_empty(), "{args:?}");
        assert!(err.contains("Try 'sysdeck-backup-run --help'."), "{err}");
    }
}

#[test]
fn the_folders_of_the_tools_are_a_list_and_a_bad_list_ends_with_two_and_says_why() {
    let (line, _, _) = read(&["snapshot", "--bin-dir", "/usr/sbin:/usr/bin"]);
    let dirs = line.unwrap().bin_dirs;
    assert_eq!(dirs.path_env(), PathBuf::from("/usr/sbin:/usr/bin"));
    for bad in ["", "/a::/b", ":/a", "bin", "/a:/a"] {
        let (line, out, err) = read(&["snapshot", "--bin-dir", bad]);
        assert_eq!(line, Err(2), "{bad:?}");
        assert!(out.is_empty(), "{bad:?}");
        assert!(err.contains("--bin-dir"), "{bad:?}: {err}");
    }
}
