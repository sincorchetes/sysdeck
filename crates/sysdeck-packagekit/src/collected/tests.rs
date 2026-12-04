//! What a transaction makes of the signals it hears. The signals are made here, as the daemon
//! would send them, so what the dummy backend never says (a restart, a hostile text) is tried too.

use std::collections::HashMap;

use serde::Serialize;
use zbus::{Message, zvariant::DynamicType};

use super::*;

fn signal<B: Serialize + DynamicType>(member: &str, body: &B) -> Message {
    Message::signal(
        "/1_transaction",
        "org.freedesktop.PackageKit.Transaction",
        member.to_owned(),
    )
    .build(body)
    .unwrap()
}

/// What `take` does with a signal, and what it says about the end.
fn hear<B: Serialize + DynamicType>(
    collected: &mut Collected,
    progress: &mut Progress,
    member: &str,
    body: &B,
) -> bool {
    collected.take(member, &signal(member, body), progress)
}

fn waiting() -> Progress {
    Progress {
        status: Status::Waiting,
        percent: None,
    }
}

const POWERTOP: &str = "powertop;1.8-1.fc8;i386;fedora";

#[test]
fn a_package_signal_adds_a_package_with_a_cleaned_summary() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    let last = hear(
        &mut got,
        &mut progress,
        "Package",
        &(8u32, POWERTOP, "Power\u{1b}[2J monitor\nline"),
    );
    assert!(!last);
    assert_eq!(got.packages.len(), 1);
    assert_eq!(got.packages[0].info, Info::Security);
    assert_eq!(got.packages[0].id.name(), "powertop");
    assert_eq!(got.packages[0].summary, "Power [2J monitor line");
}

#[test]
fn a_package_whose_id_is_not_one_is_dropped() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    for id in ["", "nope", "a b;1;x;y", "a;1;x"] {
        hear(&mut got, &mut progress, "Package", &(2u32, id, "x"));
    }
    assert!(got.packages.is_empty());
}

#[test]
fn a_list_of_packages_is_taken_in_order() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    let list = vec![
        (2u32, POWERTOP.to_owned(), "one".to_owned()),
        (2u32, "bad".to_owned(), "dropped".to_owned()),
        (
            1u32,
            "kernel;1;x86_64;installed".to_owned(),
            "two".to_owned(),
        ),
    ];
    hear(&mut got, &mut progress, "Packages", &list);
    let names: Vec<&str> = got.packages.iter().map(|p| p.id.name()).collect();
    assert_eq!(names, ["powertop", "kernel"]);
}

#[test]
fn a_package_sent_more_than_once_is_kept_once_in_its_place() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    let kernel = "kernel;1;x86_64;installed";
    for id in [POWERTOP, kernel, POWERTOP, POWERTOP] {
        hear(&mut got, &mut progress, "Package", &(2u32, id, "s"));
    }
    // The same package being something else is another line.
    hear(&mut got, &mut progress, "Package", &(1u32, kernel, "s"));
    hear(&mut got, &mut progress, "Finished", &(1u32, 0u32));
    let names: Vec<&str> = got.packages.iter().map(|p| p.id.name()).collect();
    assert_eq!(names, ["powertop", "kernel", "kernel"]);
}

#[test]
fn no_more_packages_are_kept_than_the_bound() {
    let mut got = Collected::new();
    for n in 0..MAX_PACKAGES + 10 {
        got.add_package(package(2, &format!("p{n};1;x86_64;repo"), "s"));
    }
    assert_eq!(got.packages.len(), MAX_PACKAGES);
}

#[test]
fn the_worst_restart_asked_is_the_one_kept() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    for kind in [3u32, 6, 2] {
        hear(&mut got, &mut progress, "RequireRestart", &(kind, POWERTOP));
    }
    assert_eq!(got.restart, Restart::System);
}

#[test]
fn an_error_and_the_end_are_told_with_the_words_of_packagekit() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    assert!(!hear(
        &mut got,
        &mut progress,
        "ErrorCode",
        &(9u32, "no space\u{1b}[31m left")
    ));
    assert_eq!(got.error, Some((9, "no space [31m left".to_owned())));
    assert!(hear(&mut got, &mut progress, "Finished", &(2u32, 100u32)));
    assert_eq!(got.exit, Exit::Failed);
}

#[test]
fn a_transaction_that_finishes_well_is_a_success_and_a_destroyed_one_is_over() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    assert!(hear(&mut got, &mut progress, "Finished", &(1u32, 5u32)));
    assert_eq!(got.exit, Exit::Success);
    assert!(hear(&mut Collected::new(), &mut progress, "Destroy", &()));
}

#[test]
fn a_signal_that_is_not_understood_changes_nothing_and_does_not_end_it() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    assert!(!hear(&mut got, &mut progress, "Message", &(1u32, "hello")));
    assert!(!hear(&mut got, &mut progress, "Package", &"not a package"));
    assert_eq!(got, Collected::new());
}

#[test]
fn an_end_that_cannot_be_read_still_ends_it_as_failed() {
    // Waiting for a better one would hold the transaction until it is given up on.
    let (mut got, mut progress) = (Collected::new(), waiting());
    assert!(hear(&mut got, &mut progress, "Finished", &"not numbers"));
    assert_eq!(got.exit, Exit::Failed);
}

#[test]
fn the_progress_follows_the_status_and_the_percentage_and_does_not_believe_more_than_a_hundred() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    let changed = |status: Option<u32>, percent: Option<u32>| {
        let mut dict: HashMap<&str, zbus::Variant> = HashMap::new();
        if let Some(s) = status {
            dict.insert("Status", s.into());
        }
        if let Some(p) = percent {
            dict.insert("Percentage", p.into());
        }
        (
            "org.freedesktop.PackageKit.Transaction",
            dict,
            Vec::<String>::new(),
        )
    };
    hear(
        &mut got,
        &mut progress,
        "PropertiesChanged",
        &changed(Some(8), Some(40)),
    );
    assert_eq!(progress.status, Status::Downloading);
    assert_eq!(progress.percent, Some(40));
    // PackageKit says 101 when it does not know.
    hear(
        &mut got,
        &mut progress,
        "PropertiesChanged",
        &changed(None, Some(101)),
    );
    assert_eq!(progress.percent, None);
    assert_eq!(progress.status, Status::Downloading, "the status stays");
    hear(
        &mut got,
        &mut progress,
        "PropertiesChanged",
        &changed(Some(9), Some(100)),
    );
    assert_eq!(
        (progress.status, progress.percent),
        (Status::Installing, Some(100))
    );
}

#[test]
fn the_detail_of_a_package_is_cleaned_and_cut() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    let long = "x".repeat(MAX_LONG + 500);
    let mut dict: HashMap<&str, zbus::Variant> = HashMap::new();
    dict.insert("package-id", POWERTOP.into());
    dict.insert("summary", "Power\u{7} monitor".into());
    dict.insert("description", long.as_str().into());
    dict.insert("license", "GPL2".into());
    dict.insert("url", "http://example.org/\u{1b}x".into());
    dict.insert("size", 103_424u64.into());
    hear(&mut got, &mut progress, "Details", &dict);
    let (id, details) = &got.details[0];
    assert_eq!(id.as_ref().map(PackageId::name), Some("powertop"));
    assert_eq!(details.summary, "Power  monitor");
    assert_eq!(details.description.chars().count(), MAX_LONG);
    assert_eq!(details.license, "GPL2");
    assert_eq!(details.url, "http://example.org/ x");
    assert_eq!(details.size, 103_424);
}

#[test]
fn an_update_detail_keeps_its_text_with_the_lines_and_a_bounded_list_of_urls() {
    let (mut got, mut progress) = (Collected::new(), waiting());
    let urls: Vec<String> = (0..MAX_URLS + 5)
        .map(|n| format!("http://bugs/{n}"))
        .collect();
    let wire: UpdateWire = (
        POWERTOP.to_owned(),
        vec![],
        vec![],
        vec![],
        urls,
        vec!["http://cve/CVE-2026-1".to_owned()],
        4,
        "Fixes\nthings\u{1b}[0m".to_owned(),
        "log".to_owned(),
        0,
        "2026-01-02T03:04:05".to_owned(),
        String::new(),
    );
    hear(&mut got, &mut progress, "UpdateDetail", &wire);
    let update = &got.updates[0];
    assert_eq!(update.id.as_ref().map(PackageId::name), Some("powertop"));
    assert_eq!(update.text, "Fixes\nthings [0m");
    assert_eq!(update.restart, Restart::System);
    assert_eq!(update.bugs.len(), MAX_URLS);
    assert_eq!(update.cves, ["http://cve/CVE-2026-1"]);
    assert_eq!(update.issued, "2026-01-02T03:04:05");
    assert_eq!(update.updated, "");
}
