use super::*;

fn job(id: u32, state: &str, reason: &str) -> JobRow {
    (
        id,
        format!("u{id}"),
        "Office".into(),
        format!("doc{id}"),
        state.into(),
        reason.into(),
        1,
        10,
        0,
    )
}

fn printer(name: &str, reason: &str) -> PrinterRow {
    (name.into(), "idle".into(), true, false, reason.into())
}

fn primed() -> Notices {
    let mut notices = Notices::default();
    assert!(notices.observe(&[], &[], true).is_empty());
    notices
}

#[test]
fn what_was_there_when_the_service_started_is_not_told() {
    let mut notices = Notices::default();
    let told = notices.observe(
        &[job(1, "completed", ""), job(2, "aborted", "")],
        &[printer("Office", "media-empty")],
        true,
    );
    assert!(told.is_empty());
}

#[test]
fn nothing_is_told_until_cups_has_answered_once() {
    let mut notices = Notices::default();
    assert!(
        notices
            .observe(&[job(1, "completed", "")], &[], false)
            .is_empty()
    );
    assert!(!notices.primed);
    assert!(
        notices
            .observe(&[job(1, "completed", "")], &[], true)
            .is_empty()
    );
    assert!(notices.primed);
}

#[test]
fn a_job_that_ends_is_told_once() {
    let mut notices = primed();
    assert!(
        notices
            .observe(&[job(1, "processing", "")], &[], true)
            .is_empty()
    );
    let told = notices.observe(
        &[job(1, "completed", "job-completed-successfully")],
        &[],
        true,
    );
    assert_eq!(
        told,
        [Notice::Finished {
            printer: "Office".into(),
            title: "doc1".into()
        }]
    );
    assert!(
        notices
            .observe(&[job(1, "completed", "")], &[], true)
            .is_empty()
    );
}

#[test]
fn a_job_that_ended_between_two_reads_is_told_too() {
    let mut notices = primed();
    let told = notices.observe(&[job(1, "completed", "")], &[], true);
    assert_eq!(told.len(), 1);
}

#[test]
fn a_job_that_failed_is_told_once_with_its_reason_and_not_again_while_it_stays() {
    let mut notices = primed();
    notices.observe(&[job(1, "processing", "")], &[], true);
    let failed = job(1, "aborted", "job-aborted-by-system");
    let told = notices.observe(std::slice::from_ref(&failed), &[], true);
    assert_eq!(
        told,
        [Notice::Failed {
            printer: "Office".into(),
            title: "doc1".into(),
            reason: "job-aborted-by-system".into()
        }]
    );
    for _ in 0..3 {
        assert!(
            notices
                .observe(std::slice::from_ref(&failed), &[], true)
                .is_empty()
        );
    }
}

#[test]
fn a_job_the_user_cancelled_is_never_told() {
    let mut notices = primed();
    notices.observe(&[job(1, "pending", "")], &[], true);
    let cancelled = job(1, "canceled", "job-canceled-by-user");
    assert!(notices.observe(&[cancelled], &[], true).is_empty());
}

#[test]
fn a_job_the_system_cancelled_is_a_failure() {
    let mut notices = primed();
    notices.observe(&[job(1, "pending", "")], &[], true);
    let told = notices.observe(&[job(1, "canceled", "job-canceled-at-device")], &[], true);
    assert!(matches!(told.as_slice(), [Notice::Failed { .. }]));
}

#[test]
fn a_cups_that_goes_away_and_comes_back_tells_nothing_again() {
    let mut notices = primed();
    let ended = job(1, "aborted", "");
    notices.observe(&[job(1, "processing", "")], &[printer("Office", "")], true);
    assert_eq!(
        notices
            .observe(
                std::slice::from_ref(&ended),
                &[printer("Office", "offline")],
                true
            )
            .len(),
        2
    );
    assert!(
        notices
            .observe(std::slice::from_ref(&ended), &[], false)
            .is_empty()
    );
    assert!(
        notices
            .observe(&[ended], &[printer("Office", "offline")], true)
            .is_empty()
    );
}

#[test]
fn a_printer_that_needs_attention_is_told_once_until_it_recovers() {
    let mut notices = primed();
    let told = notices.observe(&[], &[printer("Office", "media-empty")], true);
    assert_eq!(
        told,
        [Notice::NeedsAttention {
            printer: "Office".into(),
            reason: "media-empty".into()
        }]
    );
    for _ in 0..3 {
        assert!(
            notices
                .observe(&[], &[printer("Office", "media-empty")], true)
                .is_empty()
        );
    }
    assert!(
        notices
            .observe(&[], &[printer("Office", "")], true)
            .is_empty()
    );
    assert_eq!(
        notices
            .observe(&[], &[printer("Office", "media-empty")], true)
            .len(),
        1
    );
}

#[test]
fn another_reason_of_the_same_printer_is_told() {
    let mut notices = primed();
    notices.observe(&[], &[printer("Office", "media-empty")], true);
    assert_eq!(
        notices
            .observe(&[], &[printer("Office", "media-jam")], true)
            .len(),
        1
    );
}

#[test]
fn a_flood_is_cut_to_the_most_at_once() {
    let mut notices = primed();
    let many: Vec<_> = (1..=10).map(|id| job(id, "completed", "")).collect();
    assert_eq!(notices.observe(&many, &[], true).len(), MOST_AT_ONCE);
}

#[test]
fn what_is_remembered_is_what_the_last_read_had() {
    let mut notices = primed();
    let many: Vec<_> = (1..=10).map(|id| job(id, "completed", "")).collect();
    notices.observe(
        &many,
        &[printer("A", "offline"), printer("B", "offline")],
        true,
    );
    notices.observe(&[], &[], true);
    assert!(notices.seen.is_empty() && notices.reported.is_empty());
}
