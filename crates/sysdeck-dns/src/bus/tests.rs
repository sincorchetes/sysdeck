use super::*;
use crate::{
    fake::{Fake, Machine},
    model::Protocol,
};

fn resolver(fake: &Fake, connection: Connection) -> Resolver {
    let _ = fake;
    Resolver::reading(connection, "/nonexistent".into())
}

#[tokio::test(flavor = "multi_thread")]
async fn everything_is_read_and_what_is_not_an_address_is_dropped() {
    let fake = Fake::start(Machine::default()).await;
    let s = resolver(&fake, fake.client().await)
        .snapshot()
        .await
        .unwrap();
    assert_eq!(
        (s.mode.as_str(), s.stub.as_str(), s.dnssec.as_str()),
        ("stub", "yes", "allow-downgrade")
    );
    assert_eq!(
        (s.over_tls.as_str(), s.llmnr.as_str(), s.mdns.as_str()),
        ("no", "yes", "resolve")
    );
    assert_eq!(s.servers.len(), 3, "the one with three bytes is dropped");
    assert_eq!(s.servers[0].link, Link::Global);
    assert_eq!(s.servers[1].link, Link::Index(3));
    assert_eq!(s.fallback, ["1.1.1.1".parse::<IpAddr>().unwrap()]);
    assert_eq!(
        s.current.unwrap().address,
        "192.168.1.1".parse::<IpAddr>().unwrap()
    );
    assert_eq!(s.domains.len(), 2);
    assert!(s.domains[1].route_only);
    assert_eq!(
        s.cache,
        Cache {
            size: 120,
            hits: 900,
            misses: 100
        }
    );
    assert_eq!(s.transactions, (2, 4321));
    assert_eq!(s.dnssec_verdicts.secure, 10);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_systemd_resolved_it_says_so() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let error = Resolver::reading(bus.connect().await, "/x".into())
        .snapshot()
        .await
        .unwrap_err();
    assert!(error.contains("not running"), "{error}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_is_looked_up_through_the_resolver_and_where_it_came_from_is_told() {
    let fake = Fake::start(Machine::default()).await;
    let answer = resolver(&fake, fake.client().await)
        .lookup(&Query::Name("kernel.org".into()))
        .await
        .unwrap();
    assert_eq!(answer.results, ["93.0.0.1", "2001:db8::1"]);
    assert_eq!(answer.canonical.as_deref(), Some("canonical.example"));
    assert!(answer.from.cache && answer.from.authenticated && answer.from.encrypted);
    assert_eq!(answer.from.protocol, Protocol::Dns);
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["ResolveHostname"],
        "a lookup asks for no password"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_is_looked_up_for_its_names() {
    let fake = Fake::start(Machine::default()).await;
    let answer = resolver(&fake, fake.client().await)
        .lookup(&Query::Address("1.1.1.1".parse().unwrap()))
        .await
        .unwrap();
    assert_eq!(answer.results, ["one.one.one.one"]);
    assert!(answer.from.network);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_found_is_told_in_the_words_of_the_resolver() {
    let fake = Fake::start(Machine {
        nothing_found: true,
        ..Machine::default()
    })
    .await;
    let reason = resolver(&fake, fake.client().await)
        .lookup(&Query::Name("nothing.invalid".into()))
        .await
        .unwrap_err();
    assert_eq!(reason, "'nothing.invalid' not found");
}

#[tokio::test(flavor = "multi_thread")]
async fn flushing_and_resetting_are_asked_from_a_key_press_so_polkit_may_ask() {
    let fake = Fake::start(Machine::default()).await;
    let r = resolver(&fake, fake.client().await);
    assert_eq!(r.run(&Command::Flush).await, Ok(Outcome::Done));
    assert_eq!(r.run(&Command::ResetStatistics).await, Ok(Outcome::Done));
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["FlushCaches interactive", "ResetStatistics interactive"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_is_told_with_its_reason() {
    let fake = Fake::start(Machine {
        refuses: true,
        ..Machine::default()
    })
    .await;
    let reason = resolver(&fake, fake.client().await)
        .run(&Command::Flush)
        .await
        .unwrap_err();
    assert_eq!(reason, "Interactive authentication required.");
}

#[test]
fn only_what_changes_the_resolver_is_read_again_after() {
    assert!(Command::Flush.rereads() && Command::ResetStatistics.rereads());
    assert!(!Command::Refresh.rereads());
    assert!(!Command::Lookup(Query::Name("a".into())).rereads());
}
