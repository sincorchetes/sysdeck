//! The units whose classes may not signal a process. A command past its deadline is told to die
//! by this crate, and in those units the call is refused: what ends the command is systemd, when
//! the class is gone. So each of those units must be one that is gone after each request, and
//! must say how what it leaves is ended (docs/design/security-audit.md, L2).

use std::{fs, path::PathBuf};

const NO_SIGNALS: &str =
    "SystemCallFilter=~kill tkill tgkill rt_sigqueueinfo rt_tgsigqueueinfo pidfd_send_signal";

fn units_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packaging/systemd")
}

/// The units that filter `kill` out, each with its file name and its text.
fn units_that_cannot_signal() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(units_folder()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".service.in") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        if text.lines().any(|line| line == NO_SIGNALS) {
            found.push((name, text));
        }
    }
    found.sort();
    found
}

fn value_of<'a>(unit: &'a str, key: &str) -> Option<&'a str> {
    unit.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
}

#[test]
fn the_units_that_cannot_signal_are_the_ones_known() {
    let names: Vec<String> = units_that_cannot_signal()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        names,
        [
            "sysdeck-backup-run-btrfs-snapshot@.service.in",
            "sysdeck-backup-run-zfs-snapshot@.service.in",
            "sysdeck-ufw-run@.service.in",
            "sysdeck-zfs-run-create@.service.in",
            "sysdeck-zfs-run-dataset@.service.in",
            "sysdeck-zfs-run-destroy@.service.in",
            "sysdeck-zfs-run-key@.service.in",
            "sysdeck-zfs-run-pool@.service.in",
            "sysdeck-zfs-run-read@.service.in",
        ],
        "a unit that begins to filter `kill` must say how its commands are ended"
    );
}

#[test]
fn what_a_class_that_cannot_signal_leaves_behind_is_ended_by_systemd_and_soon() {
    for (name, unit) in units_that_cannot_signal() {
        // Everything in the group of the unit, not only its main process.
        assert_eq!(value_of(&unit, "KillMode"), Some("control-group"), "{name}");
        // Killed, not only asked to end, and within seconds: the default is a minute and a half.
        let stop: u32 = value_of(&unit, "TimeoutStopSec")
            .and_then(|seconds| seconds.parse().ok())
            .unwrap_or_else(|| panic!("{name} says no TimeoutStopSec"));
        assert!((1..=30).contains(&stop), "{name}: {stop}");
        assert_ne!(value_of(&unit, "SendSIGKILL"), Some("no"), "{name}");
        // And a class that never answered does not live for ever either.
        let most: u32 = value_of(&unit, "RuntimeMaxSec")
            .and_then(|seconds| seconds.parse().ok())
            .unwrap_or_else(|| panic!("{name} says no RuntimeMaxSec"));
        assert!((1..=600).contains(&most), "{name}: {most}");
    }
}

#[test]
fn each_of_them_is_started_for_one_connection_and_is_gone_after_it() {
    for (name, _) in units_that_cannot_signal() {
        // `name@.service.in` is started by `name.socket`, once for each connection.
        let socket = name.replace("@.service.in", ".socket");
        let path = units_folder().join(&socket);
        let text = fs::read_to_string(&path)
            .or_else(|_| fs::read_to_string(units_folder().join(format!("{socket}.in"))))
            .unwrap_or_else(|error| panic!("{socket}: {error}"));
        assert_eq!(value_of(&text, "Accept"), Some("yes"), "{socket}");
    }
}
