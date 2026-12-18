//! The real adapter, against the fake cupsd of `sysdeck-ipp`: what it asks of cupsd, which is what
//! keeps the jobs of other users out and the lists bounded.

#[path = "../../sysdeck-ipp/tests/common/mod.rs"]
mod common;

use std::time::Duration;

use common::*;
use sysdeck_ipp::wire::{Attribute, Group, GroupKind};
use sysdeck_printingd::cups::{Action, Cups, OnCups};

fn cups(fake: &Fake) -> OnCups {
    OnCups::new(fake.client())
}

fn codes(seen: &[Seen]) -> Vec<u16> {
    seen.iter().map(|one| one.message.code).collect()
}

#[test]
fn the_printers_are_read_from_cupsd() {
    let fake = serve(vec![ok(vec![
        printer_group("Office"),
        printer_group("Home"),
    ])]);
    let printers = cups(&fake).printers().unwrap();
    assert_eq!(printers.len(), 2);
    assert_eq!(printers[0].name.as_str(), "Office");
    assert_eq!(codes(&fake.finish()), [0x4002]);
}

#[test]
fn the_default_is_its_name_and_none_when_there_is_no_default() {
    let fake = serve(vec![
        ok(vec![printer_group("Home")]),
        Reply::Ipp(0x0406, vec![operation_group()]),
    ]);
    let cups = cups(&fake);
    assert_eq!(cups.default_name().as_deref(), Some("Home"));
    assert_eq!(cups.default_name(), None);
}

#[test]
fn only_the_jobs_of_the_user_are_asked_for_in_every_state_and_no_more_than_the_most() {
    let fake = serve(vec![ok(vec![job_group(1, "a"), job_group(2, "b")])]);
    let jobs = cups(&fake).jobs().unwrap();
    assert_eq!(jobs.len(), 2);
    let seen = fake.finish();
    assert_eq!(
        operation_value(&seen[0], "my-jobs").unwrap().as_bool(),
        Some(true)
    );
    assert_eq!(texts(operation_value(&seen[0], "which-jobs")), "all");
    assert_eq!(
        operation_value(&seen[0], "limit").unwrap().as_i32(),
        Some(200)
    );
    assert_eq!(
        texts(operation_value(&seen[0], "requesting-user-name")),
        "alice"
    );
}

#[test]
fn a_job_is_read_by_its_id() {
    let fake = serve(vec![ok(vec![job_group(5, "a")])]);
    assert_eq!(cups(&fake).job(id(5)).unwrap().id, id(5));
    assert_eq!(codes(&fake.finish()), [0x0009]);
}

#[test]
fn each_action_is_the_operation_it_names() {
    let replies = (0..4).map(|_| ok(vec![])).collect();
    let fake = serve(replies);
    let cups = cups(&fake);
    for action in [Action::Cancel, Action::Hold, Action::Release, Action::Retry] {
        cups.act(action, id(5)).unwrap();
    }
    assert_eq!(codes(&fake.finish()), [0x0008, 0x000C, 0x000D, 0x000E]);
}

fn subscription(id: i32) -> Reply {
    ok(vec![Group::new(
        GroupKind::Subscription,
        vec![Attribute::integer("notify-subscription-id", id)],
    )])
}

#[test]
fn the_subscription_is_made_renewed_and_cancelled() {
    let fake = serve(vec![subscription(9), ok(vec![]), ok(vec![])]);
    let cups = cups(&fake);
    let made = cups.subscribe(Duration::from_secs(3600)).unwrap();
    assert_eq!(made.get(), 9);
    cups.renew(made, Duration::from_secs(3600)).unwrap();
    cups.unsubscribe(made).unwrap();
    assert_eq!(codes(&fake.finish()), [0x0016, 0x001A, 0x001B]);
}

#[test]
fn a_refusal_of_cupsd_is_an_error_of_every_call() {
    let refuse = || Reply::Ipp(0x0400, vec![operation_group()]);
    let fake = serve(vec![
        refuse(),
        refuse(),
        refuse(),
        refuse(),
        refuse(),
        refuse(),
    ]);
    let cups = cups(&fake);
    assert!(cups.printers().is_err());
    assert!(cups.jobs().is_err());
    assert!(cups.act(Action::Cancel, id(1)).is_err());
    assert!(cups.subscribe(Duration::from_secs(3600)).is_err());
    let made = sysdeck_ipp::SubscriptionId::new(1).unwrap();
    assert!(cups.renew(made, Duration::from_secs(3600)).is_err());
    assert!(cups.unsubscribe(made).is_err());
}
