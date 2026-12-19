use super::*;

fn job(id: u32, state: &str, reason: &str) -> JobRow {
    (
        id,
        format!("urn:uuid:{id}"),
        "Office".into(),
        "report.pdf".into(),
        state.into(),
        reason.into(),
        1,
        100,
        0,
    )
}

#[test]
fn a_row_is_bounded_and_has_no_control_characters() {
    let mut raw = job(1, "pending", "");
    raw.3 = format!("a\u{1b}[31m{}", "x".repeat(500));
    raw.2 = "P".repeat(500);
    let row = Row::of(raw);
    assert!(!row.title.contains('\u{1b}'));
    assert_eq!(row.title.chars().count(), MOST_TITLE);
    assert_eq!(row.printer.chars().count(), MOST_NAME);
}

#[test]
fn the_group_is_the_one_of_the_contract() {
    for (state, reason, group) in [
        ("pending", "", Group::Queued),
        ("held", "", Group::Queued),
        ("processing", "", Group::Printing),
        ("completed", "", Group::Completed),
        ("canceled", "canceled-by-user", Group::Completed),
        ("canceled", "job-canceled-at-device", Group::Error),
        ("aborted", "", Group::Error),
    ] {
        assert_eq!(
            Row::of(job(1, state, reason)).group,
            group,
            "{state} {reason}"
        );
    }
}

#[test]
fn each_action_fits_only_the_states_the_service_accepts() {
    let fits = |state: &str| {
        let row = Row::of(job(1, state, ""));
        [Action::Cancel, Action::Hold, Action::Release, Action::Retry].map(|a| row.allows(a))
    };
    assert_eq!(fits("pending"), [true, true, false, false]);
    assert_eq!(fits("held"), [true, false, true, false]);
    assert_eq!(fits("processing"), [true, false, false, false]);
    assert_eq!(fits("stopped"), [true, false, false, false]);
    for state in ["completed", "canceled", "aborted"] {
        assert_eq!(fits(state), [false, false, false, true], "{state}");
    }
}

#[test]
fn the_rows_come_by_group_with_what_needs_the_user_first_and_keep_their_order() {
    let rows = arranged(vec![
        job(1, "completed", ""),
        job(2, "pending", ""),
        job(3, "aborted", ""),
        job(4, "processing", ""),
        job(5, "pending", ""),
    ]);
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        [3, 4, 2, 5, 1]
    );
}

#[test]
fn no_more_than_the_most_are_kept() {
    let rows = arranged((1..=300).map(|n| job(n, "pending", "")).collect());
    assert_eq!(rows.len(), MOST_JOBS);
}
