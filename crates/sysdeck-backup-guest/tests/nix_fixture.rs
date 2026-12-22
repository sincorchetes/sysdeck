#![allow(clippy::unwrap_used)]

//! The file that the NixOS module writes is the file that the program reads.
//!
//! `fixtures/backup-guests` is what `environment.etc."sysdeck/backup-guests".text` evaluates to for
//! the two machines below. To make it again, evaluate `nix/backups-module.nix` through
//! `<nixpkgs/nixos>` with `services.sysdeckd.backups.quiesce.domains` set as here, and take that text.

use sysdeck_backup_guest::{DiskPin, OnAgentFailure, parse_profile, render_profile};

const FIXTURE: &str = include_str!("fixtures/backup-guests");

#[test]
fn what_the_module_writes_is_read_as_the_machines_it_was_given() {
    let machines = parse_profile(FIXTURE).unwrap();
    assert_eq!(machines.len(), 2);
    assert_eq!(
        machines[0].uuid.to_string(),
        "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11"
    );
    assert_eq!(
        machines[0].pin.to_string(),
        "9fcfb10087aa59c0444eec59996379dd1c010fbbc866343e08ed2a78e02f1f83"
    );
    assert_eq!(machines[0].on_agent_failure, OnAgentFailure::Continue);
    assert!(!machines[0].accept_inconsistent);
    assert_eq!(
        machines[1].pin,
        DiskPin::from_hex(&format!("{:0>64}", "1")).unwrap()
    );
    assert_eq!(machines[1].on_agent_failure, OnAgentFailure::Abort);
    assert!(machines[1].accept_inconsistent);
}

#[test]
fn the_program_writes_what_the_module_writes() {
    let machines = parse_profile(FIXTURE).unwrap();
    assert_eq!(render_profile(&machines), FIXTURE);
}
