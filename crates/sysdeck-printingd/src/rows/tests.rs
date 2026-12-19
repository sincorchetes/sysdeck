use sysdeck_ipp::{JobState, PrinterState, SafeText};

use super::*;
use crate::testing::{job, printer};

#[test]
fn a_printer_is_told_with_its_state_and_whether_it_is_the_default() {
    for (state, word) in [
        (PrinterState::Idle, "idle"),
        (PrinterState::Processing, "processing"),
        (PrinterState::Stopped, "stopped"),
        (PrinterState::Unknown(9), "unknown"),
    ] {
        let row = printer_row(&printer("Office", state, &[]), true);
        assert_eq!(
            row,
            ("Office".into(), word.into(), true, true, String::new())
        );
    }
    assert!(!printer_row(&printer("Office", PrinterState::Idle, &[]), false).3);
}

#[test]
fn a_printer_needs_attention_only_for_a_reason_that_is_not_the_users_choice_or_a_level() {
    let reasons = |list: &[&str]| printer_row(&printer("P", PrinterState::Idle, list), false).4;
    assert_eq!(reasons(&["none"]), "");
    assert_eq!(reasons(&["paused"]), "");
    assert_eq!(reasons(&["moving-to-paused"]), "");
    assert_eq!(reasons(&["media-low-warning", "toner-low-report"]), "");
    assert_eq!(reasons(&["none", "media-empty"]), "media-empty");
    assert_eq!(reasons(&["toner-low-report", "offline"]), "offline");
}

#[test]
fn the_reason_of_a_printer_is_cut() {
    let long = "x".repeat(300);
    let row = printer_row(&printer("P", PrinterState::Idle, &[&long]), false);
    assert!(row.4.chars().count() <= MOST_REASON);
    assert!(!row.4.is_empty());
}

#[test]
fn a_job_is_told_with_its_metadata() {
    let row = job_row(&job(
        5,
        "urn:uuid:a",
        "Office",
        JobState::Held,
        &["job-hold-until-specified"],
    ));
    assert_eq!(
        row,
        (
            5,
            "urn:uuid:a".into(),
            "Office".into(),
            "report.pdf".into(),
            "held".into(),
            "job-hold-until-specified".into(),
            12,
            1005,
            0
        )
    );
}

#[test]
fn every_state_of_a_job_has_its_word() {
    for (state, word) in [
        (JobState::Pending, "pending"),
        (JobState::Held, "held"),
        (JobState::Processing, "processing"),
        (JobState::Stopped, "stopped"),
        (JobState::Canceled, "canceled"),
        (JobState::Aborted, "aborted"),
        (JobState::Completed, "completed"),
        (JobState::Unknown(1), "unknown"),
    ] {
        assert_eq!(job_row(&job(1, "u", "P", state, &[])).4, word);
    }
}

#[test]
fn the_title_and_the_reason_of_a_job_are_cut() {
    let mut long = job(1, "u", "P", JobState::Aborted, &[]);
    long.name = SafeText::new(&"t".repeat(255), 255);
    long.printer_state_message = SafeText::new(&"m".repeat(255), 255);
    let row = job_row(&long);
    assert!(row.3.chars().count() <= MOST_TITLE && !row.3.is_empty());
    assert!(row.5.chars().count() <= MOST_REASON && !row.5.is_empty());
}

#[test]
fn the_reason_of_a_job_is_the_first_that_says_something_or_what_the_printer_said() {
    let said = job(
        1,
        "u",
        "P",
        JobState::Aborted,
        &["none", "job-canceled-at-device"],
    );
    assert_eq!(job_row(&said).5, "job-canceled-at-device");
    let mut message = job(1, "u", "P", JobState::Aborted, &["none"]);
    message.printer_state_message = SafeText::new("Out of paper", 255);
    assert_eq!(job_row(&message).5, "Out of paper");
}

#[test]
fn what_cannot_be_a_number_of_the_row_is_zero() {
    let mut odd = job(1, "u", "P", JobState::Completed, &[]);
    odd.size_kib = Some(-1);
    odd.created = Some(-5);
    odd.completed = Some(2000);
    odd.uuid = None;
    odd.printer = None;
    let row = job_row(&odd);
    assert_eq!(
        (row.1.as_str(), row.2.as_str(), row.6, row.7, row.8),
        ("", "", 0, 0, 2000)
    );
}

#[test]
fn a_printer_in_detail_says_what_the_panel_shows_and_pins_without_a_password() {
    let mut office = printer("Office", PrinterState::Stopped, &[]);
    office.accepting_jobs = false;
    office.shared = true;
    office.device_uri =
        Some(sysdeck_ipp::Uri::new("ipps://carol:pw@office.lan/ipp/print").unwrap());
    office.info = SafeText::new("The one by the door", 255);
    office.location = SafeText::new("Floor 2", 255);
    office.make_and_model = SafeText::new("Acme LaserJet", 255);
    office.uuid = Some(SafeText::new("urn:uuid:p", 255));
    office.state_change_time = Some(77);
    assert_eq!(
        printer_detail(&office, true),
        (
            "Office".into(),
            "stopped".into(),
            false,
            true,
            true,
            "ipps://office.lan/ipp/print".into(),
            "The one by the door".into(),
            "Floor 2".into(),
            "Acme LaserJet".into(),
            "urn:uuid:p".into(),
            77,
        )
    );
}

#[test]
fn what_a_printer_does_not_say_is_empty_or_zero_and_every_text_is_cut() {
    let mut bare = printer("P", PrinterState::Idle, &[]);
    let detail = printer_detail(&bare, false);
    assert_eq!((&detail.5[..], &detail.9[..], detail.10), ("", "", 0));
    bare.location = SafeText::new(&"x".repeat(1000), 1000);
    assert_eq!(printer_detail(&bare, false).7.chars().count(), MOST_DETAIL);
}
