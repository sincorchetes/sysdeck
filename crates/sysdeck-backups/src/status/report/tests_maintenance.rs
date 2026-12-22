//! The line of the maintenance, read as strictly as the lines of the calendar.

use super::*;

fn lines(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|t| (*t).to_owned()).collect()
}

fn said(rest: &str) -> Option<Maintenance> {
    parse(&lines(&[&format!("maintenance {rest}")])).maintenance
}

#[test]
fn each_state_is_its_own_word_and_a_word_that_is_not_known_is_unknown() {
    for (word, state) in [
        ("none", MaintenanceState::None),
        ("ok", MaintenanceState::Ok),
        ("interrupted", MaintenanceState::Interrupted),
        ("failed", MaintenanceState::Failed),
        ("stale", MaintenanceState::Stale),
        ("unreadable", MaintenanceState::Unreadable),
        ("something-new", MaintenanceState::Unknown),
        ("OK", MaintenanceState::Unknown),
        ("", MaintenanceState::Unknown),
    ] {
        let said = said(&format!("state={word} at=- check=- restore=-")).unwrap();
        assert_eq!(said.state, state, "{word:?}");
    }
    // None of them is any other: the key of the catalog says which.
    let keys: Vec<&str> = [
        MaintenanceState::None,
        MaintenanceState::Ok,
        MaintenanceState::Interrupted,
        MaintenanceState::Failed,
        MaintenanceState::Stale,
        MaintenanceState::Unreadable,
        MaintenanceState::Unknown,
    ]
    .iter()
    .map(|s| s.key())
    .collect();
    assert_eq!(
        keys,
        [
            "none",
            "ok",
            "interrupted",
            "failed",
            "stale",
            "unreadable",
            "unknown"
        ]
    );
}

#[test]
fn the_time_and_what_the_check_and_the_restore_test_said_are_read_whole() {
    let all = said("state=failed at=1700000000 check=failed restore=ok").unwrap();
    assert_eq!(
        all,
        Maintenance {
            state: MaintenanceState::Failed,
            at: Some(1_700_000_000),
            check: Verdict::Failed,
            restore: Verdict::Ok,
        }
    );
    let none = said("state=none at=- check=- restore=-").unwrap();
    assert_eq!(
        (none.at, none.check, none.restore),
        (None, Verdict::NotRun, Verdict::NotRun)
    );
    let mixed = said("state=ok at=0 check=ok restore=-").unwrap();
    assert_eq!(
        (mixed.at, mixed.check, mixed.restore),
        (Some(0), Verdict::Ok, Verdict::NotRun)
    );
}

#[test]
fn anything_that_is_not_exactly_the_line_is_refused_and_counted() {
    for bad in [
        "",
        "state=ok",
        "state=ok at=- check=ok",
        "state=ok at=- check=ok restore=ok extra=1",
        "state=ok at=- check=ok restore=ok ",
        "state=ok  at=- check=ok restore=ok",
        "at=- state=ok check=ok restore=ok",
        "state=ok check=ok at=- restore=ok",
        "state=ok at=x check=ok restore=ok",
        "state=ok at=-5 check=ok restore=ok",
        "state=ok at=1.5 check=ok restore=ok",
        "state=ok at=123456789012345678901 check=ok restore=ok",
        "state=ok at= check=ok restore=ok",
        "state=ok at=- check=maybe restore=ok",
        "state=ok at=- check=ok restore=OK",
        "state=ok at=- check= restore=ok",
        "State=ok at=- check=ok restore=ok",
        "state=ok\tat=- check=ok restore=ok",
        "state=ok at=- check=ok restore=ok\u{1b}[31m",
    ] {
        let report = parse(&lines(&[&format!("maintenance {bad}")]));
        assert_eq!(report.maintenance, None, "{bad:?}");
        assert_eq!(report.ignored, 1, "{bad:?}");
    }
    assert_eq!(parse(&lines(&["maintenance"])).ignored, 1);
}

#[test]
fn a_second_line_is_one_that_was_not_understood_and_the_first_stays() {
    let report = parse(&lines(&[
        "maintenance state=ok at=5 check=ok restore=ok",
        "maintenance state=failed at=6 check=failed restore=failed",
    ]));
    assert_eq!(report.maintenance.unwrap().state, MaintenanceState::Ok);
    assert_eq!(report.ignored, 1);
}

#[test]
fn a_service_that_says_nothing_of_it_leaves_it_unsaid_and_the_rest_is_read_as_ever() {
    let report = parse(&lines(&[
        "volume vg0/data",
        "calendar vg0/data state=current late=no ok=1 failed=- last=1 next=60",
    ]));
    assert_eq!(report.maintenance, None);
    assert_eq!(report.ignored, 0);
    assert_eq!(report.rows.len(), 1);
    // And the line does not take the others with it, wherever it is.
    let mixed = parse(&lines(&[
        "maintenance state=stale at=- check=- restore=-",
        "volume vg0/data",
        "maintenance nonsense",
    ]));
    assert_eq!(mixed.rows.len(), 1);
    assert_eq!(mixed.maintenance.unwrap().state, MaintenanceState::Stale);
    assert_eq!(mixed.ignored, 1);
}

#[test]
fn a_line_that_is_too_long_or_has_a_control_is_not_read() {
    let long = format!(
        "maintenance state={} at=- check=- restore=-",
        "x".repeat(600)
    );
    assert_eq!(parse(&lines(&[&long])).ignored, 1);
}
