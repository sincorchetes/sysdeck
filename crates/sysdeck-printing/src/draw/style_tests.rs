use std::sync::Arc;

use ratatui::{Terminal, backend::TestBackend, style::Color};
use sysdeck_ipp::JobState;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    backend::{PrintBackend, Printers},
    fixtures::{Fake, job, printer},
    notice::{not_accepting, not_possible},
    work::Reply,
};

fn panel() -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(Ok(Printers {
        list: vec![printer("hp"), printer("brother")],
        default: None,
    }))));
    panel.apply(Box::new(Reply::Jobs(Ok(vec![
        job(1, JobState::Pending),
        job(2, JobState::Pending),
    ]))));
    panel
}

fn buffer(panel: &mut PrintingPanel) -> ratatui::buffer::Buffer {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn row_of(buffer: &ratatui::buffer::Buffer, needle: &str) -> u16 {
    (0..buffer.area.height)
        .find(|y| {
            let line: String = (0..buffer.area.width)
                .map(|x| buffer[(x, *y)].symbol().to_owned())
                .collect();
            line.contains(needle)
        })
        .unwrap_or_else(|| panic!("{needle} is not on the screen"))
}

fn color_at(buffer: &ratatui::buffer::Buffer, row: u16) -> Color {
    buffer[(2, row)].fg
}

#[test]
fn the_title_of_the_section_with_the_keys_is_the_accent_one() {
    let mut panel = panel();
    let shown = buffer(&mut panel);
    assert_eq!(
        color_at(&shown, row_of(&shown, "Your print queue")),
        palette::accent()
    );
    assert_eq!(
        color_at(&shown, row_of(&shown, "Printers")),
        palette::muted()
    );
    panel.handle_key(crossterm::event::KeyCode::Tab, Focus::Work);
    let shown = buffer(&mut panel);
    assert_eq!(
        color_at(&shown, row_of(&shown, "Printers")),
        palette::accent()
    );
    assert_eq!(
        color_at(&shown, row_of(&shown, "Your print queue")),
        palette::muted()
    );
}

#[test]
fn only_the_row_of_the_section_with_the_keys_is_marked() {
    let mut panel = panel();
    let shown = buffer(&mut panel);
    let marked = |shown: &ratatui::buffer::Buffer, needle: &str| {
        shown[(3, row_of(shown, needle))].bg == palette::surface()
    };
    assert!(marked(&shown, "report.pdf"), "the chosen job");
    assert!(!marked(&shown, "hp "), "printers have no cursor yet");
    panel.handle_key(crossterm::event::KeyCode::Tab, Focus::Work);
    let shown = buffer(&mut panel);
    assert!(marked(&shown, "hp "));
    assert!(!marked(&shown, "report.pdf"));
}

#[test]
fn a_notice_is_green_when_it_went_well_and_red_when_it_did_not() {
    let mut panel = panel();
    let last = 11;
    panel.notice = Some(crate::notice::acted(
        crate::backend::Action::Hold,
        crate::work::Outcome::Done,
    ));
    assert_eq!(color_at(&buffer(&mut panel), last), palette::good());
    panel.notice = Some(not_possible());
    assert_eq!(color_at(&buffer(&mut panel), last), palette::bad());
    panel.notice = Some(not_accepting());
    assert_eq!(color_at(&buffer(&mut panel), last), palette::bad());
}

#[test]
fn the_question_of_a_cancel_is_a_warning() {
    let mut panel = panel();
    panel.handle_key(crossterm::event::KeyCode::Char('c'), Focus::Work);
    assert_eq!(color_at(&buffer(&mut panel), 11), palette::warn());
}

#[test]
fn while_only_one_of_the_two_readings_is_in_it_still_says_it_is_reading() {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut printers_only = PrintingPanel::new(backend.clone(), || 0);
    printers_only.apply(Box::new(Reply::Printers(Ok(Printers {
        list: vec![],
        default: None,
    }))));
    assert_eq!(
        message(&printers_only).as_deref(),
        Some("Reading the printers and the jobs...")
    );
    let mut jobs_only = PrintingPanel::new(backend, || 0);
    jobs_only.apply(Box::new(Reply::Jobs(Ok(vec![]))));
    assert_eq!(
        message(&jobs_only).as_deref(),
        Some("Reading the printers and the jobs...")
    );
    assert_eq!(message(&panel()), None);
}

#[test]
fn the_panel_has_its_title_and_its_help_line() {
    rust_i18n::set_locale("en-US");
    let panel = panel();
    assert_eq!(panel.title(), "Printing");
    assert!(panel.help().contains("c: cancel"));
}
