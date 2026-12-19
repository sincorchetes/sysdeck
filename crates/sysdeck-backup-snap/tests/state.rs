#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_snap::State::{self, *};
use sysdeck_backup_snap::Walk;

/// The table of docs/design/backups.md, written out: every pair not here is refused.
const ALLOWED: [(State, State); 20] = [
    (Idle, Checked),
    (Idle, Aborted),
    (Idle, Dirty),
    (Checked, Snapshotted),
    (Checked, Aborted),
    (Checked, Dirty),
    (Snapshotted, Mounted),
    (Snapshotted, Unmounting),
    (Snapshotted, Removing),
    (Mounted, Copying),
    (Mounted, Unmounting),
    (Copying, Verified),
    (Copying, Unmounting),
    (Verified, Unmounting),
    (Unmounting, Removing),
    (Unmounting, Aborted),
    (Unmounting, Dirty),
    (Removing, Done),
    (Removing, Aborted),
    (Removing, Dirty),
];

#[test]
fn every_pair_of_states_is_decided_by_the_table_and_nothing_else() {
    for from in State::ALL {
        for to in State::ALL {
            assert_eq!(
                from.may_go(to),
                ALLOWED.contains(&(from, to)),
                "{from:?} -> {to:?}"
            );
        }
    }
}

#[test]
fn nothing_leaves_an_end_and_only_removing_reaches_done() {
    for end in [Done, Aborted, Dirty] {
        assert!(end.is_end());
        assert!(State::ALL.iter().all(|next| !end.may_go(*next)));
    }
    for state in State::ALL {
        if !matches!(state, Done | Aborted | Dirty) {
            assert!(!state.is_end(), "{state:?}");
        }
        assert_eq!(state.may_go(Done), state == Removing);
    }
}

#[test]
fn a_refused_move_keeps_the_state_and_marks_the_walk_broken() {
    let mut walk = Walk::new();
    assert_eq!(walk.state(), Idle);
    assert!(!walk.to(Copying));
    assert_eq!(walk.state(), Idle);
    assert!(walk.broken());
    let mut fine = Walk::default();
    assert!(fine.to(Checked));
    assert_eq!(fine.state(), Checked);
    assert!(!fine.broken());
}
