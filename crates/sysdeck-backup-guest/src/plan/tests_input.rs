#![allow(clippy::unwrap_used)]

//! The inputs that are not inputs, and what must never happen for any set of disks.

use super::tests::{
    ABORT, CONTINUE, action, on_run, outside, read_only, seen, unplaced, uuid, wanted,
};
use super::*;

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
