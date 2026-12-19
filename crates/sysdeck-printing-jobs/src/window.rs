//! What is shown, what the service tells it and what the keys do to it. Nothing here draws or
//! talks to the bus.

use sysdeck_overlay::{Content, Key, Role};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    row::{Action, Row},
    words,
};

/// The job an action is pinned to: as the user saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub printer: String,
    pub id: u32,
    pub uuid: String,
}

/// How the service answered an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Done(Action),
    /// The job is gone, or is not the one that was chosen: nothing was done.
    Changed,
    /// The service does not answer.
    Missing,
    Failed,
}

/// What the service says to the box, from the thread of the bus.
#[derive(Debug)]
pub enum Event {
    Jobs(Vec<Row>),
    /// `sysdeck-printingd` is not running.
    Missing,
    /// The service is there and CUPS does not answer it.
    CupsDown,
    Answered(Answer),
}

/// What the box asks of the thread of the bus.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Do(Action, Pin),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Nothing is shown: the jobs are being read.
    Waiting,
    Listing,
    Missing,
    CupsDown,
    /// The box was closed: it is gone.
    Done,
}

/// What was told of the last key that did something, until the next key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Said {
    Answered(Answer),
    /// The action does not fit the job as it is shown: nothing was asked.
    NotForThis,
}

pub struct Window {
    pub(crate) phase: Phase,
    pub(crate) rows: Vec<Row>,
    pub(crate) selected: usize,
    pub(crate) said: Option<Said>,
    /// Seconds since the epoch, to say how long ago a job was made.
    pub(crate) now: fn() -> u64,
    acts: UnboundedSender<Act>,
}

impl Window {
    pub fn new(acts: UnboundedSender<Act>, now: fn() -> u64) -> Self {
        Self {
            phase: Phase::Waiting,
            rows: Vec::new(),
            selected: 0,
            said: None,
            now,
            acts,
        }
    }

    pub(crate) fn chosen(&self) -> Option<&Row> {
        self.rows.get(self.selected)
    }

    /// The jobs as the service gives them now: the one that was chosen stays chosen if it is
    /// still there.
    fn listed(&mut self, rows: Vec<Row>) {
        let kept = self.chosen().and_then(|row| {
            rows.iter()
                .position(|r| (r.id, &r.uuid) == (row.id, &row.uuid))
        });
        self.selected = kept
            .unwrap_or(self.selected)
            .min(rows.len().saturating_sub(1));
        self.rows = rows;
        self.phase = Phase::Listing;
    }

    /// Asks the service for `action` on the chosen job, as the user sees it.
    fn ask(&mut self, action: Action) {
        let Some(row) = self.chosen().filter(|row| row.allows(action)) else {
            self.said = Some(Said::NotForThis);
            return;
        };
        let pin = Pin {
            printer: row.printer.clone(),
            id: row.id,
            uuid: row.uuid.clone(),
        };
        let _ = self.acts.send(Act::Do(action, pin));
    }

    fn listing(&mut self, key: Key) -> bool {
        self.said = None;
        match key {
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Down => {
                self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1));
            }
            Key::Char('c') => self.ask(Action::Cancel),
            Key::Char('h') => self.ask(Action::Hold),
            Key::Char('r') => self.ask(Action::Release),
            Key::Char('p') => self.ask(Action::Retry),
            Key::Escape => return self.finish(),
            _ => {}
        }
        true
    }

    /// The box goes, with nothing of the jobs left in it.
    fn finish(&mut self) -> bool {
        self.phase = Phase::Done;
        self.rows.clear();
        let _ = self.acts.send(Act::Quit);
        true
    }
}

impl Content for Window {
    type Event = Event;
    const NAMESPACE: &'static str = "sysdeck-printing-jobs";

    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Jobs(rows) => self.listed(rows),
            Event::Missing | Event::CupsDown => {
                self.rows.clear();
                self.phase = if matches!(event, Event::Missing) {
                    Phase::Missing
                } else {
                    Phase::CupsDown
                };
            }
            Event::Answered(answer) => self.said = Some(Said::Answered(answer)),
        }
        true
    }

    fn key(&mut self, key: Key) -> bool {
        match self.phase {
            Phase::Listing => self.listing(key),
            Phase::Missing | Phase::CupsDown if key == Key::Escape => self.finish(),
            _ => false,
        }
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        match self.phase {
            Phase::Waiting | Phase::Done => None,
            _ => Some(words::words(self)),
        }
    }
}

#[cfg(test)]
mod tests;
