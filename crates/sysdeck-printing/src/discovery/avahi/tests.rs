use std::time::{Duration, Instant};

use sysdeck_testutil::PrivateBus;

use super::*;
use crate::discovery::fake_avahi::{Announcement, Answer, Script, Seen, serve};

pub(super) const QUICK: Patience = Patience {
    browse: Duration::from_millis(600),
    resolve: Duration::from_millis(600),
};

pub(super) fn announce(names: &[&str], all_for_now: bool) -> Announcement {
    Announcement {
        items: names
            .iter()
            .map(|n| ((*n).to_owned(), "local".to_owned()))
            .collect(),
        all_for_now,
        failure: false,
    }
}

pub(super) async fn search_with(
    script: Script,
    patience: Patience,
) -> (Option<Vec<NetworkPrinter>>, Seen) {
    let bus = PrivateBus::start();
    let (_server, seen) = serve(&bus, script).await;
    let client = bus.connect().await;
    let found = search(&client, patience).await;
    let seen = std::mem::take(&mut *seen.lock().unwrap());
    (found, seen)
}

fn office() -> Answer {
    Answer::new(
        "office.local",
        "192.168.1.20",
        631,
        &[
            "rp=ipp/print",
            "ty=Acme LaserJet 4000",
            "note=Second floor",
            "UUID=0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
            "pdl=application/pdf,image/urf",
            "URF=CP1,W8",
            "Color=T",
            "Duplex=F",
        ],
    )
}

#[tokio::test]
async fn the_three_types_are_browsed_resolved_and_read() {
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipps._tcp".into(), announce(&["Office"], true));
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&["Office"], true));
    script
        .browsers
        .insert("_printer._tcp".into(), announce(&["Old"], true));
    script.answers.insert("Office".into(), office());
    script.answers.insert(
        "Old".into(),
        Answer::new("old.local.", "10.0.0.9", 515, &["rp=raw"]),
    );
    let (found, seen) = search_with(script, QUICK).await;
    let found = found.unwrap();
    assert_eq!(found.len(), 3, "{found:?}");
    let ipps = &found[0];
    assert_eq!(ipps.kind, ServiceKind::Ipps);
    assert_eq!(ipps.service.as_str(), "Office");
    assert_eq!(ipps.host.as_deref(), Some("office.local"));
    assert_eq!(ipps.address, Some("192.168.1.20".parse().unwrap()));
    assert_eq!(ipps.port, 631);
    assert_eq!(ipps.resource.as_deref(), Some("ipp/print"));
    assert_eq!(ipps.model.as_str(), "Acme LaserJet 4000");
    assert_eq!(ipps.note.as_str(), "Second floor");
    assert_eq!(
        ipps.uuid.as_deref(),
        Some("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0")
    );
    assert_eq!(ipps.formats.as_str(), "application/pdf,image/urf");
    assert_eq!((ipps.color, ipps.duplex), (Some(true), Some(false)));
    assert!(ipps.driverless);
    assert_eq!(found[1].kind, ServiceKind::Ipp);
    let lpd = &found[2];
    assert_eq!(
        (lpd.kind, lpd.host.as_deref(), lpd.port),
        (ServiceKind::Lpd, Some("old.local"), 515)
    );
    assert!(!lpd.driverless, "LPD is never driverless");
    assert_eq!(
        seen.freed.len(),
        3,
        "every browser is freed: {:?}",
        seen.freed
    );
}

#[tokio::test]
async fn without_avahi_on_the_bus_there_is_nothing_to_ask_and_nothing_is_started() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    assert_eq!(search(&client, QUICK).await, None);
}

#[tokio::test]
async fn a_service_heard_on_two_interfaces_is_listed_once() {
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&["Office", "Office"], true));
    script.answers.insert("Office".into(), office());
    let (found, seen) = search_with(script, QUICK).await;
    assert_eq!(found.unwrap().len(), 1);
    assert_eq!(seen.resolved, ["Office"], "resolved once");
}

#[tokio::test]
async fn a_service_that_cannot_be_resolved_or_has_no_port_is_not_listed() {
    let mut script = Script::default();
    script.browsers.insert(
        "_ipp._tcp".into(),
        announce(&["Gone", "Zero", "Fine"], true),
    );
    script
        .answers
        .insert("Zero".into(), Answer::new("zero.local", "10.0.0.1", 0, &[]));
    script.answers.insert(
        "Fine".into(),
        Answer::new("fine.local", "10.0.0.2", 631, &[]),
    );
    let (found, _) = search_with(script, QUICK).await;
    let found = found.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].service.as_str(), "Fine");
    assert!(
        !found[0].driverless,
        "no URF and no pdl: nothing says it prints by itself"
    );
}

#[tokio::test]
async fn a_slow_resolution_is_given_up_in_time() {
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&["Slow", "Quick"], true));
    let mut slow = Answer::new("slow.local", "10.0.0.3", 631, &[]);
    slow.delay = Duration::from_secs(5);
    script.answers.insert("Slow".into(), slow);
    script.answers.insert(
        "Quick".into(),
        Answer::new("quick.local", "10.0.0.4", 631, &[]),
    );
    let started = Instant::now();
    let (found, _) = search_with(script, QUICK).await;
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    let found = found.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].service.as_str(), "Quick");
}

#[tokio::test]
async fn a_browser_that_never_says_all_for_now_ends_at_the_deadline_with_what_it_has() {
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&["Office"], false));
    script.answers.insert("Office".into(), office());
    let started = Instant::now();
    let (found, seen) = search_with(script, QUICK).await;
    assert!(started.elapsed() >= QUICK.browse, "waited for the deadline");
    assert!(started.elapsed() < Duration::from_secs(4));
    assert_eq!(found.unwrap().len(), 1);
    assert_eq!(seen.freed.len(), 3);
}

#[tokio::test]
async fn a_failure_of_a_browser_ends_it_at_once() {
    let mut script = Script::default();
    let mut failing = announce(&["Office"], false);
    failing.failure = true;
    script.browsers.insert("_ipp._tcp".into(), failing);
    script
        .browsers
        .insert("_ipps._tcp".into(), announce(&[], true));
    script
        .browsers
        .insert("_printer._tcp".into(), announce(&[], true));
    script.answers.insert("Office".into(), office());
    let patient = Patience {
        browse: Duration::from_secs(10),
        resolve: QUICK.resolve,
    };
    let started = Instant::now();
    let (found, _) = search_with(script, patient).await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "did not wait ten seconds"
    );
    assert_eq!(found.unwrap().len(), 1);
}

#[tokio::test]
async fn no_more_than_sixty_four_are_kept_over_all_the_types() {
    let names: Vec<String> = (0..200).map(|n| format!("P{n}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&refs, true));
    for name in &names {
        script
            .answers
            .insert(name.clone(), Answer::new("h.local", "10.0.0.5", 631, &[]));
    }
    let (found, seen) = search_with(script, QUICK).await;
    assert_eq!(found.unwrap().len(), MOST_NETWORK);
    assert_eq!(
        seen.resolved.len(),
        MOST_NETWORK,
        "the rest is not even resolved"
    );
}

#[tokio::test]
async fn names_that_are_too_long_are_not_listed() {
    let long = "x".repeat(MOST_NAME_BYTES + 1);
    let exact = "y".repeat(MOST_NAME_BYTES);
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&[&long, &exact], true));
    script
        .answers
        .insert(long, Answer::new("a.local", "10.0.0.6", 631, &[]));
    script
        .answers
        .insert(exact, Answer::new("b.local", "10.0.0.7", 631, &[]));
    let (found, _) = search_with(script, QUICK).await;
    let found = found.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].host.as_deref(), Some("b.local"));
}

#[tokio::test]
async fn hostile_names_and_records_are_neutralized() {
    let name = "Evil\u{1b}]52;c;AAAA\u{7}\u{202e}Printer";
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&[name], true));
    script.answers.insert(
        name.into(),
        Answer::new(
            "evil host;rm -rf",
            "not-an-address",
            631,
            &[
                "rp=../../etc/passwd",
                "ty=Model\u{1b}[31m",
                "UUID=zzzz",
                "Color=maybe",
            ],
        ),
    );
    let (found, _) = search_with(script, QUICK).await;
    let printer = &found.unwrap()[0];
    assert!(
        !printer
            .service
            .as_str()
            .contains(['\u{1b}', '\u{7}', '\u{202e}']),
        "{printer:?}"
    );
    assert_eq!(
        printer.host, None,
        "a host with a space or a semicolon is dropped"
    );
    assert_eq!(printer.address, None);
    assert_eq!(printer.resource, None, "a resource with .. is dropped");
    assert!(!printer.model.as_str().contains('\u{1b}'));
    assert_eq!((printer.uuid.clone(), printer.color), (None, None));
}
