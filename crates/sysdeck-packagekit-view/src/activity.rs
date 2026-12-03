//! What is known of something being done, and the keys that act on it. Drawing is in
//! [`crate::draw`].

use std::collections::VecDeque;

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Event, Info, PackageId, Progress, Status};
use sysdeck_panel::PAGE;

/// Most lines of the log kept: the oldest go.
const MOST_LINES: usize = 500;

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    Phase(Status),
    Package(Info, PackageId),
}

/// What a key asks of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    /// Stop what is being done.
    Cancel,
    /// It is over and has been read.
    Close,
}

/// Something being done, from its start until the user closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub(crate) title: String,
    pub(crate) progress: Option<Progress>,
    pub(crate) log: VecDeque<Entry>,
    /// How many lines up from the end the log is shown; zero follows what comes.
    pub(crate) back: usize,
    /// How it ended, and whether well.
    pub(crate) outcome: Option<(String, bool)>,
}

impl Activity {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            progress: None,
            log: VecDeque::new(),
            back: 0,
            outcome: None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// Takes in what the transaction told. Nothing is heard after the end.
    pub fn take(&mut self, event: Event) {
        if self.is_finished() {
            return;
        }
        match event {
            Event::Progress(progress) => {
                let changed = self.progress.map(|p| p.status) != Some(progress.status);
                self.progress = Some(progress);
                let worth_a_line = !matches!(
                    progress.status,
                    Status::Waiting | Status::Finished | Status::Other
                );
                if changed && worth_a_line {
                    self.add(Entry::Phase(progress.status));
                }
            }
            Event::Package(package) => self.add(Entry::Package(package.info, package.id)),
        }
    }

    fn add(&mut self, entry: Entry) {
        if self.log.back() == Some(&entry) {
            return;
        }
        self.log.push_back(entry);
        if self.log.len() > MOST_LINES {
            self.log.pop_front();
        }
        // Someone reading upwards stays on what they were reading.
        if self.back > 0 {
            self.back = (self.back + 1).min(self.log.len());
        }
    }

    pub fn finish(&mut self, text: impl Into<String>, good: bool) {
        self.outcome = Some((text.into(), good));
    }

    /// Moves the log, `lines` up if positive. The drawing stops it at the first line.
    pub fn scroll(&mut self, lines: isize) {
        self.back = self.back.saturating_add_signed(lines).min(self.log.len());
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Asked {
        let page = isize::try_from(PAGE).unwrap_or(10);
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll(1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll(-1),
            KeyCode::PageUp => self.scroll(page),
            KeyCode::PageDown => self.scroll(-page),
            KeyCode::Char('c') if !self.is_finished() => return Asked::Cancel,
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') if self.is_finished() => {
                return Asked::Close;
            }
            _ => {}
        }
        Asked::Nothing
    }
}

#[cfg(test)]
mod tests;
