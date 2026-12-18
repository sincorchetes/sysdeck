//! The queue of the user: id, printer, state, size, age, name and why it is in that state.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_ipp::{Job, JobState};
use sysdeck_panel::palette;

use super::{muted, row};
use crate::backend::Failure;
use crate::{
    panel::{PrintingPanel, Section},
    text::{age, clean, fit, size},
};

const ID_WIDTH: usize = 7;
const PRINTER_WIDTH: usize = 16;
const STATE_WIDTH: usize = 11;
const SIZE_WIDTH: usize = 10;
const AGE_WIDTH: usize = 5;
const NAME_WIDTH: usize = 32;
const REASON: usize = 80;

pub fn draw(panel: &mut PrintingPanel, frame: &mut Frame, area: Rect) {
    if matches!(panel.jobs, Some(Err(Failure::ServiceMissing))) {
        let text = t!("view_service_missing").into_owned();
        frame.render_widget(Paragraph::new(muted(text)), area);
        return;
    }
    if panel.job_list().is_empty() {
        frame.render_widget(Paragraph::new(muted(t!("no_jobs").into_owned())), area);
        return;
    }
    let now = (panel.clock)();
    let focused = panel.section == Section::Jobs;
    let lines: Vec<_> = panel
        .job_list()
        .iter()
        .enumerate()
        .map(|(place, job)| row(line(job, now), focused && place == panel.job_cursor))
        .collect();
    panel
        .job_scroll
        .reveal(panel.job_cursor, usize::from(area.height));
    panel.job_scroll.show(frame, area, lines);
}

fn line(job: &Job, now: i64) -> Line<'static> {
    let (state, color) = state(job.state);
    let printer = job
        .printer
        .as_ref()
        .map_or_else(String::new, ToString::to_string);
    let created = job
        .created
        .map_or_else(String::new, |at| age(i64::from(at), now));
    let size = job.size_kib.map_or_else(String::new, size);
    let text = Style::new().fg(palette::text());
    Line::from(vec![
        Span::styled(fit(&format!(" {}", job.id), ID_WIDTH), text),
        Span::styled(fit(&printer, PRINTER_WIDTH), text),
        Span::styled(fit(&state, STATE_WIDTH), Style::new().fg(color)),
        Span::styled(fit(&size, SIZE_WIDTH), text),
        Span::styled(fit(&created, AGE_WIDTH), text),
        Span::styled(fit(job.name.as_str(), NAME_WIDTH), text),
        Span::styled(
            clean(&reason(job), REASON),
            Style::new().fg(palette::muted()),
        ),
    ])
}

fn state(state: JobState) -> (String, Color) {
    let (key, color) = match state {
        JobState::Pending => ("job_pending", palette::text()),
        JobState::Held => ("job_held", palette::warn()),
        JobState::Processing => ("job_processing", palette::accent()),
        JobState::Stopped | JobState::Aborted => ("job_stopped", palette::bad()),
        JobState::Canceled => ("job_canceled", palette::muted()),
        JobState::Completed => ("job_completed", palette::good()),
        JobState::Unknown(_) => ("job_unknown", palette::muted()),
    };
    (t!(key).into_owned(), color)
}

/// The reason cupsd gives, and the message of the printer when it has one. `none` is no reason.
fn reason(job: &Job) -> String {
    let mut reasons: Vec<&str> = job
        .state_reasons
        .iter()
        .map(|reason| reason.as_str())
        .filter(|reason| *reason != "none")
        .collect();
    if !job.printer_state_message.is_empty() {
        reasons.push(job.printer_state_message.as_str());
    }
    reasons.join(", ")
}

#[cfg(test)]
mod tests {
    use sysdeck_ipp::SafeText;

    use super::*;
    use crate::fixtures::job;

    #[test]
    fn no_reason_is_empty_and_reasons_come_with_the_message_of_the_printer() {
        let mut made = job(1, JobState::Held);
        assert_eq!(reason(&made), "");
        made.state_reasons = vec![
            SafeText::new("job-hold-until-specified", 255),
            SafeText::new("none", 255),
        ];
        made.printer_state_message = SafeText::new("Out of paper", 255);
        assert_eq!(reason(&made), "job-hold-until-specified, Out of paper");
    }
}
