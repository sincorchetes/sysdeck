#![allow(clippy::unwrap_used)]

use sysdeck_backup_snap::{LvmName, Source};
use sysdeck_libvirt::{DomainXml, XmlHash};

use super::*;

fn uuid(n: u8) -> DomainUuid {
    DomainUuid::from_bytes([n; 16]).unwrap()
}

fn hash(n: u8) -> XmlHash {
    DomainXml::new(format!("<domain><name>vm{n}</name></domain>").as_bytes())
        .unwrap()
        .hash()
}

fn volume() -> Source {
    Source::Lvm {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("vms").unwrap(),
    }
}

fn on_run() -> Disk {
    Disk {
        placement: Placement::OnRun(volume()),
        writable: true,
    }
}

fn outside() -> Disk {
    Disk {
        placement: Placement::OutsideRun,
        writable: true,
    }
}

fn unplaced() -> Disk {
    Disk {
        placement: Placement::Unplaced,
        writable: true,
    }
}

fn read_only(disk: Disk) -> Disk {
    Disk {
        writable: false,
        ..disk
    }
}

fn wanted(policy: OnAgentFailure, accept: bool) -> Wanted {
    Wanted {
        uuid: uuid(1),
        xml_pin: hash(1),
        on_agent_failure: policy,
        accept_inconsistent: accept,
    }
}

fn seen(running: bool, xml: u8, disks: Vec<Disk>) -> Seen {
    Seen {
        uuid: uuid(1),
        running,
        xml_now: hash(xml),
        disks,
    }
}

/// The action for one machine pinned with `wanted`, seen as `seen`.
fn action(wanted: Wanted, seen: Option<Seen>) -> Action {
    let plan = plan(&[wanted], &seen.into_iter().collect::<Vec<_>>()).unwrap();
    assert_eq!(plan.items().len(), 1);
    plan.items()[0].action
}

const CONTINUE: OnAgentFailure = OnAgentFailure::Continue;
const ABORT: OnAgentFailure = OnAgentFailure::Abort;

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
            xml_pin: hash(n),
            ..wanted(CONTINUE, false)
        })
        .collect();
    let seen = vec![
        Seen {
            uuid: uuid(2),
            running: true,
            xml_now: hash(2),
            disks: vec![on_run()],
        },
        Seen {
            uuid: uuid(9),
            running: true,
            xml_now: hash(9),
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
            xml_pin: hash(2),
            ..wanted(CONTINUE, false)
        },
    ];
    let seen = [Seen {
        uuid: uuid(2),
        running: true,
        xml_now: hash(2),
        disks: vec![on_run(), outside()],
    }];
    let plan = plan(&wanted, &seen).unwrap();
    assert_eq!(plan.aborts(), [(uuid(2), Cause::Partial)]);
    assert!(!plan.may_go_on());
}

#[test]
fn an_input_that_is_not_one_is_an_error() {
    let one = wanted(CONTINUE, false);
    assert_eq!(
        plan(&[one.clone(), one.clone()], &[]),
        Err(PlanError::DuplicateWanted(uuid(1)))
    );
    let read = seen(true, 1, vec![]);
    assert_eq!(
        plan(std::slice::from_ref(&one), &[read.clone(), read]),
        Err(PlanError::DuplicateSeen(uuid(1)))
    );
    let many: Vec<Wanted> = (1..=u8::try_from(MAX_DOMAINS + 1).unwrap())
        .map(|n| Wanted {
            uuid: uuid(n),
            ..one.clone()
        })
        .collect();
    assert_eq!(plan(&many, &[]), Err(PlanError::TooManyDomains));
    let heavy = seen(true, 1, vec![on_run(); MAX_DISKS + 1]);
    assert_eq!(
        plan(&[one], &[heavy]),
        Err(PlanError::TooManyDisks(uuid(1)))
    );
}

#[test]
fn the_bounds_are_exact() {
    let one = wanted(CONTINUE, false);
    let at: Vec<Wanted> = (1..=u8::try_from(MAX_DOMAINS).unwrap())
        .map(|n| Wanted {
            uuid: uuid(n),
            ..one.clone()
        })
        .collect();
    assert_eq!(plan(&at, &[]).unwrap().items().len(), MAX_DOMAINS);
    let full = seen(true, 1, vec![on_run(); MAX_DISKS]);
    assert!(plan(&[one], &[full]).is_ok());
}

/// Every combination of up to three disks, of every placement and writability, under every policy:
/// what must never happen does not.
#[test]
fn nothing_is_frozen_by_mistake_for_any_set_of_disks() {
    let kinds = [on_run(), outside(), unplaced()]
        .into_iter()
        .flat_map(|disk| [disk.clone(), read_only(disk)])
        .collect::<Vec<_>>();
    let mut sets: Vec<Vec<Disk>> = vec![vec![]];
    for _ in 0..3 {
        let longer: Vec<Vec<Disk>> = sets
            .iter()
            .flat_map(|set| {
                kinds.iter().map(move |disk| {
                    let mut more = set.clone();
                    more.push(disk.clone());
                    more
                })
            })
            .collect();
        sets.extend(longer);
    }
    for disks in sets {
        for (policy, accept) in [
            (CONTINUE, false),
            (CONTINUE, true),
            (ABORT, false),
            (ABORT, true),
        ] {
            let got = action(wanted(policy, accept), Some(seen(true, 1, disks.clone())));
            let written: Vec<&Disk> = disks.iter().filter(|d| d.writable).collect();
            let all_on_run = !written.is_empty()
                && written
                    .iter()
                    .all(|d| matches!(d.placement, Placement::OnRun(_)));
            match got {
                Action::Freeze { partial: false } => assert!(all_on_run, "{disks:?}"),
                Action::Freeze { partial: true } => {
                    assert!(accept && !all_on_run, "{disks:?}");
                    assert!(
                        written
                            .iter()
                            .any(|d| matches!(d.placement, Placement::OnRun(_)))
                    );
                }
                Action::Skip(Skipped::NothingOnTheRun) => assert!(
                    written.iter().all(|d| d.placement == Placement::OutsideRun),
                    "{disks:?}"
                ),
                Action::Skip(Skipped::NotRunning) => panic!("it runs: {disks:?}"),
                Action::CrashConsistent(_) | Action::Abort(_) => assert!(!all_on_run, "{disks:?}"),
            }
        }
    }
}
