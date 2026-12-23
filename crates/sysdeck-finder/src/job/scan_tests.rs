#![allow(clippy::unwrap_used)]

use std::time::Duration;

use sysdeck_finder_index::write_atomic;

use super::tests::{Running, summary_of};
use super::*;
use crate::testing::{FakeScanner, Place, index};

async fn verdict(job: &mut Running, path: &str, kind: Kind) -> (String, Verdict) {
    job.ask(Request::Check {
        path: path.into(),
        kind,
        then: Then::Copy,
    })
    .await;
    match job.next().await {
        Some(Message::Checked {
            absolute, verdict, ..
        }) => (absolute, verdict),
        other => panic!("not checked: {other:?}"),
    }
}

#[tokio::test]
async fn a_path_is_looked_at_again_and_offered_only_if_it_is_what_the_index_said() {
    let place = Place::new();
    place.write(&["a.txt", "dir/", "gone.txt", "was-a-file", "link"]);
    let file = place.file("a.txt");
    std::fs::create_dir_all(place.plan.home.join("dir")).unwrap();
    std::fs::create_dir_all(place.plan.home.join("was-a-file")).unwrap();
    std::os::unix::fs::symlink(&file, place.plan.home.join("link")).unwrap();
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    let (absolute, found) = verdict(&mut job, "a.txt", Kind::File).await;
    assert_eq!(
        (absolute.as_str(), found),
        (file.to_str().unwrap(), Verdict::Present)
    );
    assert_eq!(
        verdict(&mut job, "dir", Kind::Directory).await.1,
        Verdict::Present
    );
    assert_eq!(
        verdict(&mut job, "gone.txt", Kind::File).await.1,
        Verdict::Gone
    );
    // A folder where the index said a file, and a link where it said a file: not what it said.
    assert_eq!(
        verdict(&mut job, "was-a-file", Kind::File).await.1,
        Verdict::Changed
    );
    assert_eq!(
        verdict(&mut job, "link", Kind::File).await.1,
        Verdict::Changed
    );
    assert_eq!(
        verdict(&mut job, "a.txt", Kind::Directory).await.1,
        Verdict::Changed
    );
}

#[tokio::test]
async fn a_path_that_could_leave_the_home_is_never_offered() {
    let place = Place::new();
    place.write(&["a"]);
    let outside = place.dir.path().join("secret");
    std::fs::write(&outside, "x").unwrap();
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    for path in [
        "../secret",
        "../../etc/passwd",
        "/etc/passwd",
        "a/../../secret",
        "",
    ] {
        assert_eq!(
            verdict(&mut job, path, Kind::File).await.1,
            Verdict::Gone,
            "{path:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_scan_that_is_started_is_waited_for_and_the_new_index_is_shown_when_it_ends() {
    let place = Place::new();
    place.write(&["old"]);
    let folder = place.plan.folder.clone();
    let scanner = FakeScanner::doing(move || {
        std::thread::sleep(Duration::from_millis(20));
        write_atomic(&folder, &index(&["new/", "new/one", "new/two"])).unwrap();
    });
    let mut job = Running::start(Some(place.plan.clone()), scanner.clone());
    job.next().await;
    job.ask(Request::Scan).await;
    assert!(matches!(
        job.next().await,
        Some(Message::ScanStarted(Ok(())))
    ));
    assert_eq!(summary_of(job.next().await).map(|s| s.entries), Some(3));
    assert_eq!(scanner.times(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_scan_that_cannot_be_started_is_said_and_nothing_is_waited_for() {
    let place = Place::new();
    place.write(&["old"]);
    let scanner = FakeScanner::failing("no user manager");
    let mut job = Running::start(Some(place.plan.clone()), scanner);
    job.next().await;
    job.ask(Request::Scan).await;
    match job.next().await {
        Some(Message::ScanStarted(Err(error))) => assert_eq!(error, "no user manager"),
        other => panic!("not an error: {other:?}"),
    }
    place.write(&["changed"]);
    assert!(job.next().await.is_none(), "it went on waiting");
}

#[tokio::test(start_paused = true)]
async fn the_wait_for_a_scan_ends_after_ten_minutes() {
    let place = Place::new();
    place.write(&["old"]);
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    job.ask(Request::Scan).await;
    job.next().await;
    time::sleep(Duration::from_secs(u64::from(MOST_POLLS) + 5)).await;
    std::thread::sleep(Duration::from_millis(20));
    place.write(&["late", "later"]);
    assert!(job.next().await.is_none(), "the wait was still going");
}

#[tokio::test(start_paused = true)]
async fn the_wait_for_a_scan_sees_a_change_that_comes_late_but_in_time() {
    let place = Place::new();
    place.write(&["old"]);
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    job.ask(Request::Scan).await;
    job.next().await;
    time::sleep(Duration::from_secs(u64::from(MOST_POLLS) - 20)).await;
    std::thread::sleep(Duration::from_millis(20));
    place.write(&["late", "later"]);
    assert_eq!(summary_of(job.next().await).map(|s| s.entries), Some(2));
}

#[test]
fn the_unit_that_is_started_is_the_one_that_is_packaged() {
    assert_eq!(UNIT, "sysdeck-finder-scan.service");
    let template = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging/user")
        .join(format!("{UNIT}.in"));
    assert!(template.exists(), "{template:?}");
}

#[test]
fn the_wait_is_a_second_for_ten_minutes() {
    assert_eq!(POLL, Duration::from_secs(1));
    assert_eq!(u64::from(MOST_POLLS) * POLL.as_secs(), 600);
}

#[tokio::test]
async fn the_answer_says_what_the_look_was_for() {
    let place = Place::new();
    place.write(&["a.txt"]);
    place.file("a.txt");
    let mut job = Running::start(Some(place.plan.clone()), FakeScanner::ok());
    job.next().await;
    for asked_for in [Then::Copy, Then::Reveal] {
        job.ask(Request::Check {
            path: "a.txt".into(),
            kind: Kind::File,
            then: asked_for,
        })
        .await;
        match job.next().await {
            Some(Message::Checked { then, .. }) => assert_eq!(then, asked_for),
            other => panic!("not checked: {other:?}"),
        }
    }
}
