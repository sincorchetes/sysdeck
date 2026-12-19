use std::sync::Arc;

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_ipp::{JobState, PrinterName, PrinterState, SafeText, Uri};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    backend::{Failure, PrintBackend, Printers},
    fixtures::{Fake, job, printer},
    work::Reply,
};

const NOW: i64 = 1_000 + 7_200;

fn screen(panel: &mut PrintingPanel, height: u16) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(150, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn loaded(printers: Vec<sysdeck_ipp::Printer>, jobs: Vec<sysdeck_ipp::Job>) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || NOW);
    let default = PrinterName::new("hp").ok();
    panel.apply(Box::new(Reply::Printers(Ok(Printers {
        list: printers,
        default,
    }))));
    panel.apply(Box::new(Reply::Jobs(Ok(jobs))));
    panel
}

#[test]
fn the_printers_show_state_default_acceptance_and_place() {
    let mut other = printer("brother");
    other.state = PrinterState::Stopped;
    other.accepting_jobs = false;
    other.device_uri = Some(Uri::new("ipps://carol:pw@brother.lan/ipp/print").unwrap());
    let mut panel = loaded(vec![printer("hp"), other], vec![]);
    let text = screen(&mut panel, 14);
    assert!(text.contains("hp [default]"), "{text}");
    assert!(
        text.contains("idle") && text.contains("accepting jobs"),
        "{text}"
    );
    assert!(
        text.contains("stopped") && text.contains("not accepting jobs"),
        "{text}"
    );
    assert!(text.contains("Office · Acme LaserJet"), "{text}");
    assert!(text.contains("ipps://brother.lan/ipp/print"), "{text}");
    assert!(!text.contains("carol") && !text.contains("pw@"), "{text}");
    assert!(
        text.contains("Printers") && text.contains("Your print queue"),
        "{text}"
    );
}

#[test]
fn the_queue_shows_every_column_of_the_job() {
    let mut held = job(42, JobState::Held);
    held.state_reasons = vec![SafeText::new("job-hold-until-specified", 255)];
    held.size_kib = Some(2048);
    let mut panel = loaded(vec![printer("hp")], vec![held, job(43, JobState::Pending)]);
    let text = screen(&mut panel, 12);
    for want in [
        "42",
        "hp",
        "held",
        "2.0 MiB",
        "2h",
        "report.pdf",
        "job-hold-until-specified",
        "waiting",
        "12 KiB",
    ] {
        assert!(text.contains(want), "{want} missing in\n{text}");
    }
}

#[test]
fn an_empty_system_says_so_without_inventing_rows() {
    let mut panel = loaded(vec![], vec![]);
    let text = screen(&mut panel, 8);
    assert!(text.contains("No printer is set up"), "{text}");
    assert!(text.contains("You have no jobs waiting"), "{text}");
}

#[test]
fn cupsd_that_does_not_run_gives_one_message_and_no_table() {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || NOW);
    panel.apply(Box::new(Reply::Printers(Err(Failure::NotRunning))));
    panel.apply(Box::new(Reply::Jobs(Err(Failure::NotRunning))));
    let text = screen(&mut panel, 8);
    assert!(text.contains("CUPS is not running."), "{text}");
    for table in ["Printers", "Your print queue", "No printer", "waiting"] {
        assert!(!text.contains(table), "{table} in\n{text}");
    }
}

#[test]
fn the_other_problems_have_their_own_message_and_nothing_is_read_yet_says_so() {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || NOW);
    assert!(screen(&mut panel, 4).contains("Reading the printers"));
    panel.apply(Box::new(Reply::Printers(Err(Failure::NeedsAuthorization))));
    assert!(screen(&mut panel, 4).contains("needs authorization"));
    panel.apply(Box::new(Reply::Printers(Err(Failure::Other))));
    assert!(screen(&mut panel, 4).contains("could not be read"));
}

#[test]
fn hostile_text_never_puts_a_control_character_on_the_screen() {
    let mut bad = job(9, JobState::Pending);
    bad.name = SafeText::new("a\u{1b}]52;c;AAAA\u{7}b", 255);
    let mut hostile = printer("hp");
    hostile.location = SafeText::new("x", 255);
    let mut panel = loaded(vec![hostile], vec![bad]);
    panel.confirm = Some(crate::panel::Confirm {
        pin: crate::work::Pin::of(&job(9, JobState::Pending)),
        name: "q\u{1b}[31m\u{9b}z".into(),
    });
    let text = screen(&mut panel, 10);
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );
    assert!(text.contains("q [31m z"), "{text}");
}

#[test]
fn the_cancel_question_names_the_job_and_a_notice_has_its_color() {
    let mut panel = loaded(vec![printer("hp")], vec![job(9, JobState::Pending)]);
    panel.on_open();
    panel.handle_key(crossterm::event::KeyCode::Char('c'), Focus::Work);
    let text = screen(&mut panel, 10);
    assert!(
        text.contains("Cancel job 9 \"report.pdf\"? y: yes"),
        "{text}"
    );
    panel.handle_key(crossterm::event::KeyCode::Char('n'), Focus::Work);
    panel.notice = Some(crate::notice::not_possible());
    assert!(screen(&mut panel, 10).contains("not in a state"));
}

#[test]
fn the_list_scrolls_to_keep_the_chosen_job_in_sight() {
    let jobs = (1..=30).map(|n| job(n, JobState::Pending)).collect();
    let mut panel = loaded(vec![printer("hp")], jobs);
    for _ in 0..25 {
        panel.handle_key(crossterm::event::KeyCode::Char('j'), Focus::Work);
    }
    let text = screen(&mut panel, 10);
    assert!(text.contains("26"), "{text}");
    assert!(!text.contains(" 1 "), "{text}");
}

#[test]
fn a_queue_without_its_service_is_said_in_the_queue_and_the_printers_stay() {
    let mut panel = loaded(vec![printer("hp")], vec![]);
    panel.apply(Box::new(Reply::Jobs(Err(Failure::ServiceMissing))));
    let text = screen(&mut panel, 14);
    assert!(text.contains("hp [default]"), "{text}");
    assert!(
        text.contains("printing service of sysdeck is not running"),
        "{text}"
    );
    assert!(!text.contains("CUPS is not running"), "{text}");
}

#[test]
fn cups_not_running_still_takes_the_whole_view_before_a_missing_service() {
    let mut panel = loaded(vec![], vec![]);
    panel.apply(Box::new(Reply::Printers(Err(Failure::NotRunning))));
    panel.apply(Box::new(Reply::Jobs(Err(Failure::ServiceMissing))));
    assert_eq!(panel.problem(), Some(Failure::NotRunning));
    let text = screen(&mut panel, 14);
    assert!(text.contains("CUPS is not running"), "{text}");
}

#[test]
fn a_missing_service_alone_is_not_a_problem_of_the_whole_view() {
    let mut panel = loaded(vec![printer("hp")], vec![]);
    panel.apply(Box::new(Reply::Jobs(Err(Failure::ServiceMissing))));
    assert_eq!(panel.problem(), None);
}

#[test]
fn printers_without_their_service_are_said_in_the_printers_and_the_queue_still_shows() {
    let mut panel = loaded(vec![], vec![job(1, JobState::Pending)]);
    panel.apply(Box::new(Reply::Printers(Err(Failure::ServiceMissing))));
    let text = screen(&mut panel, 14);
    assert!(
        text.contains("printing service of sysdeck is not running"),
        "{text}"
    );
    assert!(!text.contains("CUPS is not running"), "{text}");
    assert!(!text.contains("No printer is set up"), "{text}");
}
