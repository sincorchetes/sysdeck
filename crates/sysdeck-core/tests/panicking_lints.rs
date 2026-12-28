//! The privileged programs refuse, when they are built, the code that can panic or wrap:
//! `unwrap`, `expect`, `panic!`, indexing and unchecked arithmetic (L11 of
//! `docs/design/security-audit.md`). A service that panics on something that came from outside
//! is a service that can be stopped from outside, and a number that wraps is a bound that is
//! checked against the wrong number.
//!
//! The crates named here have the lints denied at each of their roots, for what is not a test.
//! A crate is added to the list when its code is brought to pass them; the ones that are not
//! here yet are written in the audit.

use std::{fs, path::Path};

const LINTS: [&str; 5] = [
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
    "clippy::indexing_slicing",
    "clippy::arithmetic_side_effects",
];

/// The crate that the services and the TUI share, whole; the services of the system bus, the programs of the login manager, the binding to PAM, what
/// they share, the tool that root runs to give a service its files, and the system backups:
/// their service, their driver, their classes and the libraries those are built from.
const HELD: [&str; 41] = [
    "sysdeck-core",
    "sysdeck-grant",
    "sysdeck-groupd",
    "sysdeck-repod",
    "sysdeck-netd",
    "sysdeck-selinuxd",
    "sysdeck-sysctld",
    "sysdeck-logindd",
    "sysdeckd",
    "sysdeck-signalsd",
    "sysdeck-priorityd",
    "sysdeck-powerd",
    "sysdeck-fand",
    "sysdeck-gpud",
    "sysdeck-ufwd",
    "sysdeck-zfsd",
    "sysdeck-entryd",
    "sysdeck-entry-worker",
    "sysdeck-session-exec",
    "sysdeck-entry",
    "sysdeck-authz",
    "sysdeck-audit",
    "sysdeck-backup-proc",
    "sysdeck-backupd",
    "sysdeck-backup-cycle",
    "sysdeck-backup-lvm",
    "sysdeck-backup-zfs-run",
    "sysdeck-backup-btrfs-run",
    "sysdeck-backup-capture",
    "sysdeck-backup-restore",
    "sysdeck-backup-guest-run",
    "sysdeck-backup-wire",
    "sysdeck-backup-snap",
    "sysdeck-backup-zfs",
    "sysdeck-backup-btrfs",
    "sysdeck-backup-state",
    "sysdeck-backup-key",
    "sysdeck-backup-guest",
    "sysdeck-backup-schedule",
    "sysdeck-backup-custody",
    "sysdeck-pam",
];

/// The files a crate is built from: its library, its program and each program of `src/bin`.
fn roots(name: &str) -> Vec<std::path::PathBuf> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(name)
        .join("src");
    let mut found: Vec<_> = ["lib.rs", "main.rs"]
        .iter()
        .map(|file| source.join(file))
        .filter(|path| path.is_file())
        .collect();
    if let Ok(programs) = fs::read_dir(source.join("bin")) {
        found.extend(
            programs
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "rs")),
        );
    }
    found
}

/// Whether the text denies every one of the lints for what is not a test, as an attribute of
/// the crate.
fn denies_them(text: &str) -> bool {
    let Some(attribute) = text
        .split("#![cfg_attr(")
        .skip(1)
        .map(|rest| rest.split(")]").next().unwrap_or_default())
        .find(|attribute| attribute.contains("not(test)") && attribute.contains("deny("))
    else {
        return false;
    };
    LINTS.iter().all(|lint| attribute.contains(lint))
}

#[test]
fn each_privileged_crate_denies_the_code_that_can_panic_at_every_root() {
    for name in HELD {
        let roots = roots(name);
        assert!(!roots.is_empty(), "{name} has no root");
        for root in roots {
            let text = fs::read_to_string(&root).expect("a root");
            assert!(denies_them(&text), "{} does not deny them", root.display());
        }
    }
}

#[test]
fn the_rule_reads_the_attribute_and_not_a_comment_or_a_part_of_it() {
    let whole = "#![cfg_attr(\n    not(test),\n    deny(\n        clippy::unwrap_used,\n        clippy::expect_used,\n        clippy::panic,\n        clippy::indexing_slicing,\n        clippy::arithmetic_side_effects\n    )\n)]\n";
    assert!(denies_them(whole));
    assert!(!denies_them(
        &whole.replace("clippy::indexing_slicing,\n", "")
    ));
    assert!(!denies_them(&whole.replace("deny(", "warn(")));
    assert!(!denies_them(&whole.replace("not(test)", "test")));
    assert!(!denies_them(
        "// clippy::unwrap_used clippy::expect_used clippy::panic"
    ));
    assert!(!denies_them(""));
}
