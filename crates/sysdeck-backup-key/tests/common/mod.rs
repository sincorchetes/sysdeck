//! A `systemd-creds` that is a script, for the tests of the real sealer.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use sysdeck_backup_key::{CredName, Mode, Pcrs, Sealing, Secret, SystemdCreds};
use sysdeck_testutil::TempDir;

/// A script with no program but the shell's own (a clean environment has no `PATH`): it writes down
/// what it was called with, copies its input into the file it was told to make, and does what a
/// marker file next to it says when it says anything.
const STUB: &str = r#"#!/bin/sh
d=${0%/*}
echo "$@" >> "$d/calls"
echo "env:$LC_ALL:$HOME:$PATH" >> "$d/calls"
[ -e "$d/fail" ] && exit 1
if [ -e "$d/hang" ]; then while :; do :; done; fi
if [ -e "$d/exact" ]; then i=0; while [ $i -lt 4096 ]; do printf a; i=$((i+1)); done; exit 0; fi
if [ -e "$d/over" ]; then i=0; while [ $i -lt 4097 ]; do printf a; i=$((i+1)); done; exit 0; fi
if [ -e "$d/flood" ]; then i=0; while [ $i -lt 600 ]; do printf 'aaaaaaaaaa'; i=$((i+1)); done; exit 0; fi
case "$1" in
  has-tpm2)
    if [ -e "$d/partial-tpm" ]; then printf "partial\n-firmware\n+driver\n+system\n+subsystem\n+libraries\n  +libtss2-esys.so.0\n"; exit 1; fi
    if [ -e "$d/no-libraries" ]; then printf "partial\n+firmware\n+driver\n-libraries\n"; exit 1; fi
    if [ -e "$d/no-tpm" ]; then printf "no\n-firmware\n-driver\n-libraries\n"; exit 1; fi
    [ -e "$d/tpm" ]; exit $? ;;
  encrypt)
    for last; do :; done
    [ -e "$d/nofile" ] && exit 0
    IFS= read -r line
    printf '%s' "$line" > "$last"
    [ -e "$d/partial" ] && exit 1
    exit 0 ;;
  decrypt)
    [ -e "$d/empty" ] && exit 0
    IFS= read -r line < "$3"
    printf '%s' "$line"
    exit 0 ;;
esac
exit 2
"#;

pub struct Stub {
    pub dir: TempDir,
}

impl Stub {
    pub fn new() -> Self {
        let dir = TempDir::new("creds-stub");
        let program = dir.path().join("systemd-creds");
        fs::write(&program, STUB).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    pub fn program(&self) -> PathBuf {
        self.dir.path().join("systemd-creds")
    }

    pub fn mark(&self, name: &str) {
        fs::write(self.dir.path().join(name), "").unwrap();
    }

    pub fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.path().join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn sealer(&self, deadline_ms: u64) -> SystemdCreds {
        SystemdCreds::new(&self.program(), Duration::from_millis(deadline_ms)).unwrap()
    }
}

pub fn name() -> CredName {
    CredName::new("repokey").unwrap()
}

pub fn secret() -> Secret {
    Secret::new(b"the key of the repository".to_vec()).unwrap()
}

pub fn tpm() -> Sealing {
    Sealing::new(Mode::Tpm2, Pcrs::secure_boot())
}
