#![allow(clippy::unwrap_used)]

use crate::pin::DiskPin;
use sysdeck_backup_snap::{LvmName, Source};

use super::*;

pub(super) fn uuid(n: u8) -> DomainUuid {
    DomainUuid::from_bytes([n; 16]).unwrap()
}

pub(super) fn hash(n: u8) -> DiskPin {
    DiskPin::from_bytes([n; 32])
}

pub(super) fn volume() -> Source {
    Source::Lvm {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("vms").unwrap(),
    }
}

pub(super) fn on_run() -> Disk {
    Disk {
        placement: Placement::OnRun(volume()),
        writable: true,
    }
}

pub(super) fn outside() -> Disk {
    Disk {
        placement: Placement::OutsideRun,
        writable: true,
    }
}

pub(super) fn unplaced() -> Disk {
    Disk {
        placement: Placement::Unplaced,
        writable: true,
    }
}

pub(super) fn read_only(disk: Disk) -> Disk {
    Disk {
        writable: false,
        ..disk
    }
}

pub(super) fn wanted(policy: OnAgentFailure, accept: bool) -> Wanted {
    Wanted {
        uuid: uuid(1),
        pin: hash(1),
        on_agent_failure: policy,
        accept_inconsistent: accept,
    }
}

pub(super) fn seen(running: bool, xml: u8, disks: Vec<Disk>) -> Seen {
    Seen {
        uuid: uuid(1),
        running,
        pin_now: hash(xml),
        disks,
    }
}

/// The action for one machine pinned with `wanted`, seen as `seen`.
pub(super) fn action(wanted: Wanted, seen: Option<Seen>) -> Action {
    let plan = plan(&[wanted], &seen.into_iter().collect::<Vec<_>>()).unwrap();
    assert_eq!(plan.items().len(), 1);
    plan.items()[0].action
}

pub(super) const CONTINUE: OnAgentFailure = OnAgentFailure::Continue;
pub(super) const ABORT: OnAgentFailure = OnAgentFailure::Abort;

#[test]
fn everything_on_the_run_is_frozen() {
    for disks in [vec![on_run()], vec![on_run(), on_run()]] {
        let seen = seen(true, 1, disks);
        assert_eq!(
            action(wanted(CONTINUE, false), Some(seen)),
            Action::Freeze { partial: false }
        );
    }
}

#[test]
fn a_machine_that_does_not_run_is_skipped_whatever_else_is_wrong() {
    for xml in [1, 2] {
        for disks in [vec![on_run()], vec![on_run(), outside()], vec![unplaced()]] {
            let seen = seen(false, xml, disks);
            assert_eq!(
                action(wanted(ABORT, false), Some(seen)),
                Action::Skip(Skipped::NotRunning)
            );
        }
    }
}

#[test]
fn a_machine_that_libvirt_does_not_have_follows_the_policy() {
    assert_eq!(
        action(wanted(CONTINUE, false), None),
        Action::CrashConsistent(Cause::Missing)
    );
    assert_eq!(
        action(wanted(ABORT, false), None),
        Action::Abort(Cause::Missing)
    );
}

#[test]
fn a_machine_that_is_not_the_one_pinned_follows_the_policy() {
    let changed = || Some(seen(true, 2, vec![on_run()]));
    assert_eq!(
        action(wanted(CONTINUE, false), changed()),
        Action::CrashConsistent(Cause::Changed)
    );
    assert_eq!(
        action(wanted(ABORT, false), changed()),
        Action::Abort(Cause::Changed)
    );
    // Accepting an inconsistent machine does not accept another machine.
    assert_eq!(
        action(wanted(ABORT, true), changed()),
        Action::Abort(Cause::Changed)
    );
}

#[test]
fn what_is_all_outside_the_run_is_skipped_and_what_writes_nowhere_too() {
    for disks in [
        vec![outside()],
        vec![outside(), outside()],
        vec![],
        vec![read_only(on_run())],
        vec![read_only(unplaced()), outside()],
    ] {
        assert_eq!(
            action(wanted(ABORT, false), Some(seen(true, 1, disks.clone()))),
            Action::Skip(Skipped::NothingOnTheRun),
            "{disks:?}"
        );
    }
}

#[test]
fn what_is_partly_on_the_run_stops_it_unless_it_was_accepted() {
    for disks in [
        vec![on_run(), outside()],
        vec![outside(), on_run()],
        vec![on_run(), unplaced()],
        vec![on_run(), outside(), unplaced()],
    ] {
        // The agent has nothing to do with it: `Continue` does not make it pass.
        for policy in [CONTINUE, ABORT] {
            assert_eq!(
                action(wanted(policy, false), Some(seen(true, 1, disks.clone()))),
                Action::Abort(Cause::Partial),
                "{disks:?}"
            );
            assert_eq!(
                action(wanted(policy, true), Some(seen(true, 1, disks.clone()))),
                Action::Freeze { partial: true },
                "{disks:?}"
            );
        }
    }
}

#[test]
fn what_writes_only_where_nobody_knows_is_not_taken_for_outside() {
    for disks in [vec![unplaced()], vec![unplaced(), outside()]] {
        assert_eq!(
            action(wanted(CONTINUE, false), Some(seen(true, 1, disks.clone()))),
            Action::CrashConsistent(Cause::Unplaced),
            "{disks:?}"
        );
        assert_eq!(
            action(wanted(ABORT, true), Some(seen(true, 1, disks))),
            Action::Abort(Cause::Unplaced)
        );
    }
}

#[test]
fn a_disk_that_is_not_written_does_not_make_a_machine_partial() {
    let disks = vec![on_run(), read_only(outside()), read_only(unplaced())];
    assert_eq!(
        action(wanted(CONTINUE, false), Some(seen(true, 1, disks))),
        Action::Freeze { partial: false }
    );
}

#[test]
fn there_is_one_item_for_each_machine_in_the_order_of_the_profile() {
    let wanted: Vec<Wanted> = [3, 1, 2]
        .into_iter()
        .map(|n| Wanted {
            uuid: uuid(n),
            pin: hash(n),
            ..wanted(CONTINUE, false)
        })
        .collect();
    let seen = vec![
        Seen {
            uuid: uuid(2),
            running: true,
            pin_now: hash(2),
            disks: vec![on_run()],
        },
        Seen {
            uuid: uuid(9),
            running: true,
            pin_now: hash(9),
            disks: vec![outside()],
        },
    ];
    let plan = plan(&wanted, &seen).unwrap();
    let who: Vec<DomainUuid> = plan.items().iter().map(|item| item.uuid).collect();
    assert_eq!(who, [uuid(3), uuid(1), uuid(2)]);
    assert_eq!(plan.to_freeze(), [uuid(2)]);
    assert_eq!(
        plan.crash_consistent(),
        [(uuid(3), Cause::Missing), (uuid(1), Cause::Missing)]
    );
    assert!(plan.aborts().is_empty());
    assert!(plan.may_go_on());
}

#[test]
fn one_machine_that_stops_the_run_names_itself() {
    let wanted = [
        Wanted {
            uuid: uuid(1),
            ..wanted(CONTINUE, false)
        },
        Wanted {
            uuid: uuid(2),
            pin: hash(2),
            ..wanted(CONTINUE, false)
        },
    ];
    let seen = [Seen {
        uuid: uuid(2),
        running: true,
        pin_now: hash(2),
        disks: vec![on_run(), outside()],
    }];
    let plan = plan(&wanted, &seen).unwrap();
    assert_eq!(plan.aborts(), [(uuid(2), Cause::Partial)]);
    assert!(!plan.may_go_on());
}
