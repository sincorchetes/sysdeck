use super::*;
use crate::wire::Attribute;
use crate::wire::{GroupKind, OutOfBand, StringKind};

fn text(name: &str, kind: StringKind, value: &str) -> Attribute {
    Attribute::string(name, kind, value)
}

fn printer_group() -> Group {
    Group::new(
        GroupKind::Printer,
        vec![
            text("printer-name", StringKind::Name, "Office_1"),
            Attribute::single("printer-state", Value::Enum(4)),
            Attribute::new(
                "printer-state-reasons",
                vec![
                    Value::text(StringKind::Keyword, "media-empty-warning"),
                    Value::text(StringKind::Keyword, "toner-low-report"),
                ],
            ),
            Attribute::boolean("printer-is-accepting-jobs", true),
            Attribute::boolean("printer-is-shared", true),
            text(
                "device-uri",
                StringKind::Uri,
                "ipp://bob:secret@10.0.0.7:631/ipp/print",
            ),
            text("printer-info", StringKind::Text, "Second floor"),
            text("printer-location", StringKind::Text, "Room 2"),
            text("printer-make-and-model", StringKind::Text, "Acme Laser 9"),
            text("printer-uuid", StringKind::Uri, "urn:uuid:1234"),
            Attribute::integer("printer-state-change-time", 1234),
        ],
    )
}

#[test]
fn a_printer_is_read_from_its_group() {
    let printer = Printer::from_group(&printer_group()).unwrap();
    assert_eq!(printer.name.as_str(), "Office_1");
    assert_eq!(printer.state, PrinterState::Processing);
    assert_eq!(
        printer
            .state_reasons
            .iter()
            .map(SafeText::as_str)
            .collect::<Vec<_>>(),
        ["media-empty-warning", "toner-low-report"]
    );
    assert!(printer.accepting_jobs && printer.shared);
    assert_eq!(
        printer.device_uri.unwrap().as_str(),
        "ipp://10.0.0.7:631/ipp/print"
    );
    assert_eq!(printer.info.as_str(), "Second floor");
    assert_eq!(printer.location.as_str(), "Room 2");
    assert_eq!(printer.make_and_model.as_str(), "Acme Laser 9");
    assert_eq!(printer.uuid.unwrap().as_str(), "urn:uuid:1234");
    assert_eq!(printer.state_change_time, Some(1234));
}

#[test]
fn printer_states_map_from_the_enum() {
    for (n, state) in [
        (3, PrinterState::Idle),
        (4, PrinterState::Processing),
        (5, PrinterState::Stopped),
        (0, PrinterState::Unknown(0)),
        (6, PrinterState::Unknown(6)),
        (2, PrinterState::Unknown(2)),
    ] {
        assert_eq!(PrinterState::from_enum(n), state);
    }
}

#[test]
fn a_printer_without_a_usable_name_is_skipped() {
    for name in ["bad name", "a/b", "", "é"] {
        let group = Group::new(
            GroupKind::Printer,
            vec![text("printer-name", StringKind::Name, name)],
        );
        assert!(Printer::from_group(&group).is_none(), "{name:?}");
    }
    assert!(Printer::from_group(&Group::new(GroupKind::Printer, vec![])).is_none());
    let integer = Group::new(
        GroupKind::Printer,
        vec![Attribute::integer("printer-name", 3)],
    );
    assert!(Printer::from_group(&integer).is_none());
}

#[test]
fn a_bare_printer_has_safe_defaults() {
    let group = Group::new(
        GroupKind::Printer,
        vec![text("printer-name", StringKind::Name, "p")],
    );
    let printer = Printer::from_group(&group).unwrap();
    assert_eq!(printer.state, PrinterState::Unknown(0));
    assert!(!printer.accepting_jobs && !printer.shared);
    assert!(printer.state_reasons.is_empty() && printer.info.is_empty());
    assert!(
        printer.device_uri.is_none()
            && printer.uuid.is_none()
            && printer.state_change_time.is_none()
    );
}

#[test]
fn hostile_printer_texts_are_neutralized() {
    let group = Group::new(
        GroupKind::Printer,
        vec![
            text("printer-name", StringKind::Name, "p"),
            text(
                "printer-info",
                StringKind::Text,
                "\u{1b}]52;c;AAAA\u{7}info",
            ),
            text("printer-location", StringKind::Text, &"x".repeat(1000)),
            Attribute::new(
                "printer-state-reasons",
                vec![Value::text(StringKind::Keyword, "a\nb\u{202e}c")],
            ),
            text("device-uri", StringKind::Uri, "file:///etc/pass wd"),
            text("printer-uuid", StringKind::Uri, "u\u{1b}[0m"),
        ],
    );
    let printer = Printer::from_group(&group).unwrap();
    assert!(!printer.info.as_str().contains('\u{1b}'));
    assert_eq!(printer.location.as_str().chars().count(), TEXT_WIDTH);
    assert_eq!(printer.state_reasons[0].as_str(), "a\u{FFFD}bc");
    assert!(printer.device_uri.is_none());
    assert_eq!(printer.uuid.unwrap().as_str(), "u\u{FFFD}[0m");
}

#[test]
fn out_of_band_and_wrong_types_read_as_missing() {
    let group = Group::new(
        GroupKind::Printer,
        vec![
            text("printer-name", StringKind::Name, "p"),
            Attribute::single("printer-info", Value::OutOfBand(OutOfBand::NoValue)),
            Attribute::single("printer-state", Value::text(StringKind::Keyword, "idle")),
            Attribute::single("printer-is-shared", Value::Integer(1)),
        ],
    );
    let printer = Printer::from_group(&group).unwrap();
    assert!(printer.info.is_empty() && !printer.shared);
    assert_eq!(printer.state, PrinterState::Unknown(0));
}

#[test]
fn only_so_many_reasons_are_kept() {
    let many = (0..MAX_VALUES_PER_ATTRIBUTE)
        .map(|_| Value::text(StringKind::Keyword, "r"))
        .collect();
    let group = Group::new(
        GroupKind::Printer,
        vec![
            text("printer-name", StringKind::Name, "p"),
            Attribute::new("printer-state-reasons", many),
        ],
    );
    assert_eq!(
        Printer::from_group(&group).unwrap().state_reasons.len(),
        MAX_VALUES_PER_ATTRIBUTE
    );
}

fn job_group() -> Group {
    Group::new(
        GroupKind::Job,
        vec![
            Attribute::integer("job-id", 42),
            text(
                "job-printer-uri",
                StringKind::Uri,
                "ipp://localhost/printers/Office_1",
            ),
            text("job-name", StringKind::Name, "report.pdf"),
            text("job-originating-user-name", StringKind::Name, "alice"),
            Attribute::single("job-state", Value::Enum(9)),
            Attribute::new(
                "job-state-reasons",
                vec![Value::text(
                    StringKind::Keyword,
                    "job-completed-successfully",
                )],
            ),
            Attribute::integer("job-k-octets", 12),
            Attribute::integer("time-at-creation", 100),
            Attribute::integer("time-at-completed", 160),
            text("job-uuid", StringKind::Uri, "urn:uuid:job"),
            text("job-printer-state-message", StringKind::Text, "all fine"),
        ],
    )
}

#[test]
fn a_job_is_read_from_its_group() {
    let job = Job::from_group(&job_group()).unwrap();
    assert_eq!(job.id.get(), 42);
    assert_eq!(job.printer.unwrap().as_str(), "Office_1");
    assert_eq!(job.name.as_str(), "report.pdf");
    assert_eq!(job.owner.as_str(), "alice");
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(job.state_reasons[0].as_str(), "job-completed-successfully");
    assert_eq!(
        (job.size_kib, job.created, job.completed),
        (Some(12), Some(100), Some(160))
    );
    assert_eq!(job.uuid.unwrap().as_str(), "urn:uuid:job");
    assert_eq!(job.printer_state_message.as_str(), "all fine");
}

#[test]
fn job_states_map_from_the_enum_and_say_whether_they_are_final() {
    let table = [
        (3, JobState::Pending, false),
        (4, JobState::Held, false),
        (5, JobState::Processing, false),
        (6, JobState::Stopped, false),
        (7, JobState::Canceled, true),
        (8, JobState::Aborted, true),
        (9, JobState::Completed, true),
        (10, JobState::Unknown(10), false),
        (2, JobState::Unknown(2), false),
    ];
    for (n, state, is_final) in table {
        assert_eq!(JobState::from_enum(n), state);
        assert_eq!(state.is_final(), is_final, "{state:?}");
    }
}

#[test]
fn a_job_without_a_valid_id_is_skipped() {
    for id in [0, -3] {
        assert!(
            Job::from_group(&Group::new(
                GroupKind::Job,
                vec![Attribute::integer("job-id", id)]
            ))
            .is_none()
        );
    }
    assert!(Job::from_group(&Group::new(GroupKind::Job, vec![])).is_none());
}

#[test]
fn the_queue_comes_from_the_uri_of_the_printer_of_a_job() {
    let queue = |uri: &str| queue_of(uri).map(|name| name.as_str().to_owned());
    assert_eq!(queue("ipp://localhost/printers/hp"), Some("hp".into()));
    assert_eq!(queue("ipp://localhost/classes/team"), Some("team".into()));
    assert_eq!(
        queue("ipp://host:631/printers/a/printers/b"),
        Some("b".into())
    );
    for uri in [
        "ipp://localhost/",
        "ipp://localhost/printers/",
        "ipp://localhost/printers/a b",
        "ipp://localhost/printers/a/b",
        "hp",
    ] {
        assert_eq!(queue(uri), None, "{uri}");
    }
}

#[test]
fn hostile_job_texts_are_neutralized() {
    let group = Group::new(
        GroupKind::Job,
        vec![
            Attribute::integer("job-id", 1),
            text("job-name", StringKind::Name, "\u{1b}]0;pwned\u{7}"),
            text("job-originating-user-name", StringKind::Name, "al\u{0}ice"),
        ],
    );
    let job = Job::from_group(&group).unwrap();
    assert!(!job.name.as_str().chars().any(char::is_control));
    assert_eq!(job.name.as_str(), "\u{FFFD}]0;pwned\u{FFFD}");
    assert!(job.printer.is_none() && job.uuid.is_none());
    assert_eq!(job.state, JobState::Unknown(0));
}

#[test]
fn the_attribute_lists_name_what_the_readers_use() {
    for name in PRINTER_ATTRIBUTES {
        assert!(printer_group().attribute(name).is_some(), "{name}");
    }
    for name in JOB_ATTRIBUTES {
        assert!(job_group().attribute(name).is_some(), "{name}");
    }
}
