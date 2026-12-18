//! Printers and jobs as the panels see them: read from the attribute groups of an answer, with
//! every text sanitized and every id validated. A group with no usable name or id is skipped.

use crate::{
    limits::{MAX_VALUES_PER_ATTRIBUTE, TEXT_WIDTH},
    sanitize::SafeText,
    types::{JobId, PrinterName, Uri},
    wire::{Group, Value},
};

pub(crate) const PRINTER_ATTRIBUTES: [&str; 11] = [
    "printer-name",
    "printer-state",
    "printer-state-reasons",
    "printer-is-accepting-jobs",
    "printer-is-shared",
    "device-uri",
    "printer-info",
    "printer-location",
    "printer-make-and-model",
    "printer-uuid",
    "printer-state-change-time",
];

pub(crate) const JOB_ATTRIBUTES: [&str; 11] = [
    "job-id",
    "job-printer-uri",
    "job-name",
    "job-originating-user-name",
    "job-state",
    "job-state-reasons",
    "job-k-octets",
    "time-at-creation",
    "time-at-completed",
    "job-uuid",
    "job-printer-state-message",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrinterState {
    Idle,
    Processing,
    Stopped,
    Unknown(i32),
}

impl PrinterState {
    fn from_enum(value: i32) -> Self {
        match value {
            3 => Self::Idle,
            4 => Self::Processing,
            5 => Self::Stopped,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printer {
    pub name: PrinterName,
    pub state: PrinterState,
    pub state_reasons: Vec<SafeText>,
    pub accepting_jobs: bool,
    pub shared: bool,
    /// Without any `user:password@`.
    pub device_uri: Option<Uri>,
    pub info: SafeText,
    pub location: SafeText,
    pub make_and_model: SafeText,
    pub uuid: Option<SafeText>,
    /// Seconds since the boot of cupsd, as cupsd counts them.
    pub state_change_time: Option<i32>,
}

impl Printer {
    pub(crate) fn from_group(group: &Group) -> Option<Self> {
        Some(Self {
            name: PrinterName::new(first_str(group, "printer-name")?).ok()?,
            state: PrinterState::from_enum(first_i32(group, "printer-state").unwrap_or(0)),
            state_reasons: texts(group, "printer-state-reasons"),
            accepting_jobs: first_bool(group, "printer-is-accepting-jobs").unwrap_or(false),
            shared: first_bool(group, "printer-is-shared").unwrap_or(false),
            device_uri: first_str(group, "device-uri").and_then(|raw| Uri::new(raw).ok()),
            info: text(group, "printer-info"),
            location: text(group, "printer-location"),
            make_and_model: text(group, "printer-make-and-model"),
            uuid: first_str(group, "printer-uuid").map(|raw| SafeText::new(raw, TEXT_WIDTH)),
            state_change_time: first_i32(group, "printer-state-change-time"),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Pending,
    Held,
    Processing,
    Stopped,
    Canceled,
    Aborted,
    Completed,
    Unknown(i32),
}

impl JobState {
    fn from_enum(value: i32) -> Self {
        match value {
            3 => Self::Pending,
            4 => Self::Held,
            5 => Self::Processing,
            6 => Self::Stopped,
            7 => Self::Canceled,
            8 => Self::Aborted,
            9 => Self::Completed,
            other => Self::Unknown(other),
        }
    }

    /// Whether the job can still change by itself.
    pub fn is_final(self) -> bool {
        matches!(self, Self::Canceled | Self::Aborted | Self::Completed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub id: JobId,
    /// The queue, read from the last segment of `job-printer-uri`.
    pub printer: Option<PrinterName>,
    pub name: SafeText,
    pub owner: SafeText,
    pub state: JobState,
    pub state_reasons: Vec<SafeText>,
    pub size_kib: Option<i32>,
    pub created: Option<i32>,
    pub completed: Option<i32>,
    pub uuid: Option<SafeText>,
    pub printer_state_message: SafeText,
}

impl Job {
    pub(crate) fn from_group(group: &Group) -> Option<Self> {
        Some(Self {
            id: JobId::new(first_i32(group, "job-id")?).ok()?,
            printer: first_str(group, "job-printer-uri").and_then(queue_of),
            name: text(group, "job-name"),
            owner: text(group, "job-originating-user-name"),
            state: JobState::from_enum(first_i32(group, "job-state").unwrap_or(0)),
            state_reasons: texts(group, "job-state-reasons"),
            size_kib: first_i32(group, "job-k-octets"),
            created: first_i32(group, "time-at-creation"),
            completed: first_i32(group, "time-at-completed"),
            uuid: first_str(group, "job-uuid").map(|raw| SafeText::new(raw, TEXT_WIDTH)),
            printer_state_message: text(group, "job-printer-state-message"),
        })
    }
}

fn queue_of(uri: &str) -> Option<PrinterName> {
    let (_, name) = uri
        .rsplit_once("/printers/")
        .or_else(|| uri.rsplit_once("/classes/"))?;
    PrinterName::new(name).ok()
}

fn first<'a>(group: &'a Group, name: &str) -> Option<&'a Value> {
    group.attribute(name)?.first()
}

fn first_str<'a>(group: &'a Group, name: &str) -> Option<&'a str> {
    first(group, name)?.as_str()
}

fn first_i32(group: &Group, name: &str) -> Option<i32> {
    first(group, name)?.as_i32()
}

fn first_bool(group: &Group, name: &str) -> Option<bool> {
    first(group, name)?.as_bool()
}

fn text(group: &Group, name: &str) -> SafeText {
    first_str(group, name).map_or_else(SafeText::default, |raw| SafeText::new(raw, TEXT_WIDTH))
}

fn texts(group: &Group, name: &str) -> Vec<SafeText> {
    group.attribute(name).map_or_else(Vec::new, |attribute| {
        attribute
            .values
            .iter()
            .filter_map(Value::as_str)
            .take(MAX_VALUES_PER_ATTRIBUTE)
            .map(|raw| SafeText::new(raw, TEXT_WIDTH))
            .collect()
    })
}

#[cfg(test)]
mod tests;
