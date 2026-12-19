//! A job as the box knows it, and what may be done to it. Nothing here talks to the bus.

use sysdeck_core::printing_service::{Group, JobRow, MOST_JOBS, MOST_REASON, MOST_TITLE};

/// The longest printer name and uuid kept: the service cuts them, a reply is not trusted.
const MOST_NAME: usize = 64;
const MOST_UUID: usize = 100;

/// What the user does to a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Cancel,
    Hold,
    Release,
    Retry,
}

/// A job: the id, the uuid and the printer are what an action is pinned to; the rest is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: u32,
    pub uuid: String,
    pub printer: String,
    pub title: String,
    pub state: String,
    pub reason: String,
    pub created: u64,
    pub group: Group,
}

/// Text from the service: cut, and with no control characters.
fn clean(text: &str, most: usize) -> String {
    text.chars()
        .take(most)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

impl Row {
    pub fn of(row: JobRow) -> Self {
        let (id, uuid, printer, title, state, reason, _kib, created, _ended) = row;
        let state = clean(&state, MOST_NAME);
        let reason = clean(&reason, MOST_REASON);
        Self {
            id,
            uuid: clean(&uuid, MOST_UUID),
            printer: clean(&printer, MOST_NAME),
            title: clean(&title, MOST_TITLE),
            group: Group::of(&state, &reason),
            state,
            reason,
            created,
        }
    }

    /// Whether the job is over, one way or another.
    pub fn is_final(&self) -> bool {
        matches!(self.state.as_str(), "completed" | "canceled" | "aborted")
    }

    /// Whether `action` makes sense for the job as it is shown. The service decides again.
    pub fn allows(&self, action: Action) -> bool {
        match action {
            Action::Cancel => !self.is_final(),
            Action::Hold => self.state == "pending",
            Action::Release => self.state == "held",
            Action::Retry => self.is_final(),
        }
    }
}

/// The groups in the order the box shows them: what needs the user first.
const ORDER: [Group; 4] = [
    Group::Error,
    Group::Printing,
    Group::Queued,
    Group::Completed,
];

/// The rows by group, each group newest first as the service gives them. At most [`MOST_JOBS`].
pub fn arranged(rows: Vec<JobRow>) -> Vec<Row> {
    let rows: Vec<Row> = rows.into_iter().take(MOST_JOBS).map(Row::of).collect();
    ORDER
        .iter()
        .flat_map(|group| rows.iter().filter(move |row| row.group == *group).cloned())
        .collect()
}

#[cfg(test)]
mod tests;
