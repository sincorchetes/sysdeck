mod common;

use std::time::Duration;

use common::*;
use sysdeck_ipp::{
    Error, Event, LEAST_LEASE, MOST_LEASE, SubscriptionId,
    codes::Status,
    wire::{Attribute, Group, GroupKind, Value},
};

fn subscription_reply(id: i32) -> Reply {
    ok(vec![Group::new(
        GroupKind::Subscription,
        vec![Attribute::integer("notify-subscription-id", id)],
    )])
}

fn second_group(seen: &Seen) -> &Group {
    &seen.message.groups[1]
}

fn id(n: i32) -> SubscriptionId {
    SubscriptionId::new(n).unwrap()
}

#[test]
fn a_subscription_is_made_for_dbus_with_its_events_and_a_lease() {
    let fake = serve(vec![subscription_reply(5)]);
    let made = fake
        .client()
        .create_subscription(
            &[Event::JobStateChanged, Event::PrinterStopped],
            Duration::from_secs(3600),
        )
        .unwrap();
    assert_eq!(made.get(), 5);
    let seen = fake.finish();
    assert_eq!(seen[0].message.code, 0x0016);
    assert!(seen[0].head.starts_with("POST / HTTP/1.1\r\n"));
    assert_eq!(
        texts(operation_value(&seen[0], "printer-uri")),
        "ipp://localhost/"
    );
    assert_eq!(
        texts(operation_value(&seen[0], "requesting-user-name")),
        "alice"
    );
    let asked = second_group(&seen[0]);
    assert_eq!(asked.kind, GroupKind::Subscription);
    assert_eq!(
        texts(
            asked
                .attribute("notify-recipient-uri")
                .unwrap()
                .first()
                .cloned()
        ),
        "dbus:"
    );
    let events: Vec<_> = asked
        .attribute("notify-events")
        .unwrap()
        .values
        .iter()
        .map(|value| texts(Some(value.clone())))
        .collect();
    assert_eq!(events, ["job-state-changed", "printer-stopped"]);
    assert_eq!(
        asked.attribute("notify-lease-duration").unwrap().first(),
        Some(&Value::Integer(3600))
    );
}

#[test]
fn the_lease_is_always_asked_between_its_bounds() {
    let fake = serve(vec![subscription_reply(1), subscription_reply(2)]);
    let client = fake.client();
    client
        .create_subscription(&[Event::JobCreated], Duration::ZERO)
        .unwrap();
    client
        .create_subscription(&[Event::JobCreated], Duration::MAX)
        .unwrap();
    let seen = fake.finish();
    let lease = |n: usize| {
        second_group(&seen[n])
            .attribute("notify-lease-duration")
            .unwrap()
            .first()
            .cloned()
    };
    assert_eq!(lease(0), Some(Value::Integer(LEAST_LEASE as i32)));
    assert_eq!(lease(1), Some(Value::Integer(MOST_LEASE as i32)));
}

#[test]
fn a_subscription_with_no_event_is_not_sent() {
    let fake = serve(vec![]);
    let error = fake
        .client()
        .create_subscription(&[], Duration::from_secs(600))
        .unwrap_err();
    assert!(matches!(error, Error::Invalid(_)), "{error:?}");
    assert!(fake.finish().is_empty());
}

#[test]
fn an_answer_with_no_subscription_id_or_a_bad_one_is_malformed() {
    for reply in [
        ok(vec![]),
        subscription_reply(0),
        subscription_reply(-4),
        ok(vec![Group::new(GroupKind::Subscription, vec![])]),
    ] {
        let fake = serve(vec![reply]);
        let error = fake
            .client()
            .create_subscription(&[Event::JobCreated], Duration::from_secs(600))
            .unwrap_err();
        assert!(matches!(error, Error::Malformed(_)), "{error:?}");
    }
}

#[test]
fn a_subscription_is_renewed_and_cancelled_by_its_id() {
    let fake = serve(vec![ok(vec![]), ok(vec![])]);
    let client = fake.client();
    client
        .renew_subscription(id(9), Duration::from_secs(1800))
        .unwrap();
    client.cancel_subscription(id(9)).unwrap();
    let seen = fake.finish();
    assert_eq!(seen[0].message.code, 0x001A);
    assert_eq!(
        operation_value(&seen[0], "notify-subscription-id"),
        Some(Value::Integer(9))
    );
    assert_eq!(
        second_group(&seen[0])
            .attribute("notify-lease-duration")
            .unwrap()
            .first(),
        Some(&Value::Integer(1800))
    );
    assert_eq!(seen[1].message.code, 0x001B);
    assert_eq!(
        operation_value(&seen[1], "notify-subscription-id"),
        Some(Value::Integer(9))
    );
    assert_eq!(seen[1].message.groups.len(), 1);
}

#[test]
fn a_subscription_that_cupsd_forgot_says_not_found_and_not_something_else() {
    let fake = serve(vec![Reply::Ipp(
        Status::NOT_FOUND.0,
        vec![operation_group()],
    )]);
    let error = fake
        .client()
        .renew_subscription(id(9), Duration::from_secs(600))
        .unwrap_err();
    assert!(
        matches!(&error, Error::Ipp { status, .. } if *status == Status::NOT_FOUND),
        "{error:?}"
    );
}

#[test]
fn a_job_is_restarted_by_its_uri_and_one_that_cannot_says_not_possible() {
    let fake = serve(vec![
        ok(vec![]),
        Reply::Ipp(Status::NOT_POSSIBLE.0, vec![operation_group()]),
    ]);
    let client = fake.client();
    client.restart_job(id_of_job(12)).unwrap();
    let error = client.restart_job(id_of_job(13)).unwrap_err();
    assert!(
        matches!(&error, Error::Ipp { status, .. } if *status == Status::NOT_POSSIBLE),
        "{error:?}"
    );
    let seen = fake.finish();
    assert_eq!(seen[0].message.code, 0x000E);
    assert!(seen[0].head.starts_with("POST /jobs/ HTTP/1.1\r\n"));
    assert_eq!(
        texts(operation_value(&seen[0], "job-uri")),
        "ipp://localhost/jobs/12"
    );
    // No document goes with it: what is printed again is what cupsd kept.
    assert!(seen[0].message.data.is_empty());
}

fn id_of_job(n: i32) -> sysdeck_ipp::JobId {
    sysdeck_ipp::JobId::new(n).unwrap()
}
