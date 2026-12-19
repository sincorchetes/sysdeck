//! A printer and a job as the contract tells them: bounded rows of plain texts, cut again here
//! although `sysdeck-ipp` sanitized them where it read them.

use sysdeck_core::printing_service::{
    JobRow, MOST_DETAIL, MOST_REASON, MOST_TITLE, PrinterDetail, PrinterRow,
};
use sysdeck_ipp::{Job, JobState, Printer, PrinterState, SafeText, sanitize};

const NONE: &str = "none";
/// Reasons that are the user's own choice, not something to look at.
const CHOSEN: [&str; 2] = ["paused", "moving-to-paused"];

pub fn printer_row(printer: &Printer, default: bool) -> PrinterRow {
    (
        printer.name.as_str().to_owned(),
        printer_state(printer.state).to_owned(),
        printer.accepting_jobs,
        default,
        attention(&printer.state_reasons),
    )
}

/// What the panel shows and pins of a printer. The address of its device is the one `sysdeck-ipp`
/// kept without any `user:password@`, and every text is cut again here.
pub fn printer_detail(printer: &Printer, default: bool) -> PrinterDetail {
    let text = |text: &SafeText| sanitize(text.as_str(), MOST_DETAIL);
    (
        printer.name.as_str().to_owned(),
        printer_state(printer.state).to_owned(),
        printer.accepting_jobs,
        default,
        printer.shared,
        printer
            .device_uri
            .as_ref()
            .map(|uri| sanitize(&uri.to_string(), MOST_DETAIL))
            .unwrap_or_default(),
        text(&printer.info),
        text(&printer.location),
        text(&printer.make_and_model),
        printer.uuid.as_ref().map(text).unwrap_or_default(),
        printer.state_change_time.unwrap_or(0),
    )
}

pub fn job_row(job: &Job) -> JobRow {
    (
        u32::try_from(job.id.get()).unwrap_or(0),
        job.uuid
            .as_ref()
            .map(|uuid| uuid.as_str().to_owned())
            .unwrap_or_default(),
        job.printer
            .as_ref()
            .map(|name| name.as_str().to_owned())
            .unwrap_or_default(),
        sanitize(job.name.as_str(), MOST_TITLE),
        job_state(job.state).to_owned(),
        job_reason(job),
        job.size_kib
            .and_then(|kib| u32::try_from(kib).ok())
            .unwrap_or(0),
        seconds(job.created),
        seconds(job.completed),
    )
}

fn printer_state(state: PrinterState) -> &'static str {
    match state {
        PrinterState::Idle => "idle",
        PrinterState::Processing => "processing",
        PrinterState::Stopped => "stopped",
        PrinterState::Unknown(_) => "unknown",
    }
}

fn job_state(state: JobState) -> &'static str {
    match state {
        JobState::Pending => "pending",
        JobState::Held => "held",
        JobState::Processing => "processing",
        JobState::Stopped => "stopped",
        JobState::Canceled => "canceled",
        JobState::Aborted => "aborted",
        JobState::Completed => "completed",
        JobState::Unknown(_) => "unknown",
    }
}

/// The first reason that needs the user: not `none`, not their own pause, and not a level of
/// `-warning` or `-report`, which only the window shows.
fn attention(reasons: &[SafeText]) -> String {
    reasons
        .iter()
        .map(SafeText::as_str)
        .find(|reason| {
            *reason != NONE
                && !CHOSEN.contains(reason)
                && !reason.ends_with("-warning")
                && !reason.ends_with("-report")
        })
        .map(|reason| sanitize(reason, MOST_REASON))
        .unwrap_or_default()
}

/// What the job says went on: its first reason, or else what the printer said.
fn job_reason(job: &Job) -> String {
    let first = job
        .state_reasons
        .iter()
        .map(SafeText::as_str)
        .find(|reason| *reason != NONE);
    sanitize(
        first.unwrap_or_else(|| job.printer_state_message.as_str()),
        MOST_REASON,
    )
}

fn seconds(time: Option<i32>) -> u64 {
    time.and_then(|time| u64::try_from(time).ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests;
