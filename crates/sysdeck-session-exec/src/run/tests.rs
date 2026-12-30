//! What the steps do, in which order, and what stops them: against a machine that fakes every call.

use std::collections::VecDeque;

use super::*;
use crate::run::fake::{Fake, run_fake};

#[test]
fn the_steps_go_in_this_order_with_the_user_last_and_the_checks_before_the_session() {
    let mut fake = Fake::new();

    let error = run_fake(&mut fake);

    assert!(matches!(error, Error::Exec(_)), "{error}");
    assert_eq!(
        fake.calls,
        [
            "set_groups [1000, 10, 100]",
            "set_gid 1000",
            "set_uid 1000",
            "can_become_root_again",
            "die_with_parent",
            "new_session",
            "chdir /home/ana",
            "journal_stream niri-session",
            "exec /usr/bin/niri-session",
        ]
    );
}

#[test]
fn a_process_that_is_not_root_does_nothing() {
    let mut fake = Fake::new();
    fake.effective_uid = 1000;

    assert!(matches!(run_fake(&mut fake), Error::NotRoot));
    assert!(fake.calls.is_empty());
}

#[test]
fn a_user_that_does_not_exist_gets_no_session() {
    let mut fake = Fake::new();
    fake.account = None;

    assert!(matches!(run_fake(&mut fake), Error::UnknownUser));
    assert!(fake.calls.is_empty());
}

#[test]
fn nobody_logs_in_as_uid_zero_and_nothing_is_changed_before_it_is_refused() {
    let mut fake = Fake::new();
    fake.account = Some(Account {
        uid: 0,
        gid: 0,
        groups: vec![0],
        home: "/root".into(),
    });

    assert!(matches!(run_fake(&mut fake), Error::Refused(_)));
    assert!(fake.calls.is_empty());
}

/// S-14 of the audit of 2026-12-30: what the lookups of the user opened and left open across exec
/// is caught before the session is started, after the drop and before the stream of the journal.
#[test]
fn a_descriptor_that_the_lookups_left_open_across_exec_stops_the_session() {
    let mut fake = Fake::new();
    fake.inherited = vec![9];
    assert!(matches!(run_fake(&mut fake), Error::InheritedDescriptor(9)));
    assert!(
        fake.calls
            .iter()
            .all(|call| !call.starts_with("journal_stream"))
    );
    assert!(fake.calls.iter().all(|call| !call.starts_with("exec")));
    assert!(fake.calls.iter().any(|call| call.starts_with("chdir")));
    // The three standard ones are not counted, as the first look does not.
    let mut fake = Fake::new();
    fake.inherited = vec![0, 1, 2];
    assert!(matches!(run_fake(&mut fake), Error::Exec(_)));
}

#[test]
fn a_descriptor_that_was_inherited_stops_the_login_before_anything_is_changed() {
    let mut fake = Fake::new();
    fake.descriptors = vec![0, 1, 2, 7];

    assert!(matches!(run_fake(&mut fake), Error::InheritedDescriptor(7)));
    assert!(fake.calls.is_empty());

    // The three standard ones are what it is meant to have.
    let mut fake = Fake::new();
    fake.descriptors = vec![0, 1, 2];
    assert!(matches!(run_fake(&mut fake), Error::Exec(_)));
}

#[test]
fn a_step_of_the_drop_that_fails_stops_there_and_nothing_runs() {
    for (failing, calls) in [("set_groups", 1), ("set_gid", 2), ("set_uid", 3)] {
        let mut fake = Fake::new();
        fake.fails = Some(failing);

        let error = run_fake(&mut fake);

        assert!(matches!(error, Error::Step(..)), "{failing}: {error}");
        assert_eq!(fake.calls.len(), calls, "{failing}: {:?}", fake.calls);
        assert!(!fake.calls.iter().any(|c| c.starts_with("exec")));
    }
}

#[test]
fn a_drop_that_leaves_the_saved_id_as_root_is_caught_and_nothing_runs() {
    let mut fake = Fake::new();
    fake.leaves_saved_root = true;

    let error = run_fake(&mut fake);

    assert!(matches!(error, Error::StillPrivileged(_)), "{error}");
    assert!(
        !fake
            .calls
            .iter()
            .any(|c| c.starts_with("exec") || c == "new_session")
    );
}

#[test]
fn groups_that_are_not_exactly_the_users_are_caught() {
    let mut fake = Fake::new();
    fake.ignores_groups = true;

    assert!(matches!(run_fake(&mut fake), Error::StillPrivileged(_)));
    assert!(!fake.calls.iter().any(|c| c.starts_with("exec")));
}

#[test]
fn a_process_that_can_become_root_again_is_caught() {
    let mut fake = Fake::new();
    fake.can_become_root_again = true;

    let error = run_fake(&mut fake);

    assert!(matches!(error, Error::StillPrivileged(why) if why.contains("root again")));
    assert!(
        !fake
            .calls
            .iter()
            .any(|c| c == "die_with_parent" || c.starts_with("exec"))
    );
}

#[test]
fn the_death_signal_is_asked_after_the_drop_and_a_worker_that_is_gone_stops_the_login() {
    let mut fake = Fake::new();
    // The parent is the worker before the drop and init (1) after: the worker died meanwhile.
    fake.parents = VecDeque::from([500, 1]);

    assert!(matches!(run_fake(&mut fake), Error::ParentGone));
    let drop_at = fake.calls.iter().position(|c| c == "set_uid 1000").unwrap();
    let signal_at = fake
        .calls
        .iter()
        .position(|c| c == "die_with_parent")
        .unwrap();
    assert!(
        drop_at < signal_at,
        "the drop clears the signal, so it is asked after"
    );
    assert!(!fake.calls.iter().any(|c| c.starts_with("exec")));
}

#[test]
fn a_home_that_is_not_there_is_not_a_reason_to_keep_the_user_out() {
    let mut fake = Fake::new();
    fake.home_is_there = false;

    assert!(matches!(run_fake(&mut fake), Error::Exec(_)));
    let tail = &fake.calls[fake.calls.len() - 4..];
    let stream = "journal_stream niri-session";
    let session = "exec /usr/bin/niri-session";
    assert_eq!(tail, ["chdir /home/ana", "chdir /", stream, session]);
}

#[test]
fn a_session_with_no_stream_of_the_journal_of_its_own_is_not_started() {
    let mut fake = Fake::new();
    fake.fails = Some("journal_stream");

    let error = run_fake(&mut fake);

    assert!(
        matches!(error, Error::Step(what, _) if what.contains("journal")),
        "{error}"
    );
    assert!(!fake.calls.iter().any(|call| call.starts_with("exec")));
}

#[test]
fn the_stream_of_the_journal_is_opened_as_the_user_and_never_as_root() {
    let mut fake = Fake::new();

    run_fake(&mut fake);

    let at = |name: &str| {
        let found = fake.calls.iter().position(|call| call.starts_with(name));
        found.unwrap_or_else(|| panic!("{name} in {:?}", fake.calls))
    };
    assert!(at("set_uid") < at("journal_stream"));
    assert!(at("can_become_root_again") < at("journal_stream"));
}

#[test]
fn a_session_that_cannot_be_started_is_reported_as_such() {
    let mut fake = Fake::new();

    let error = run_fake(&mut fake);

    assert!(matches!(error, Error::Exec(ref cause) if cause.to_string() == "exec was faked"));
}
