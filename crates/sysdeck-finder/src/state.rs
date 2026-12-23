//! What the panel holds and what its keys do to it. Nothing here draws or reads a key, and nothing waits:
//! what takes time is the job, which answers with messages.

use std::path::PathBuf;

use sysdeck_finder_index::{MAX_QUERY_BYTES, Query, QueryError};
use sysdeck_panel::Message;
use tokio::sync::mpsc;

use crate::job::{Message as FromJob, Request};
use crate::model::{IndexState, Row, Then, Verdict};

/// How many requests wait for the job; one that finds it full is dropped, which only a search typed over
/// by the next one can be.
const WAITING: usize = 64;

/// What was said of the last thing the user did, until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// This full path went to the clipboard.
    Copied(String),
    /// The path is no longer there, or no longer what the index said: it is not offered.
    Gone,
    Changed,
    ScanStarted,
    ScanFailed(String),
    IndexUpdated,
}

pub struct Finder {
    pub(crate) query: String,
    /// The number of the last search that was asked for: an answer with another number is old.
    seq: u64,
    pub(crate) rows: Vec<Row>,
    pub(crate) selected: usize,
    /// The first row on the screen, kept by the drawing so that the selected one is seen.
    pub(crate) offset: usize,
    pub(crate) index: IndexState,
    pub(crate) notice: Option<Notice>,
    pub(crate) query_error: Option<QueryError>,
    /// A pass was started and its index has not come yet.
    pub(crate) scanning: bool,
    to_copy: Option<String>,
    to_reveal: Option<PathBuf>,
    release_focus: bool,
    requests: mpsc::Sender<Request>,
    /// The other end of `requests`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Request>>,
}

impl Default for Finder {
    fn default() -> Self {
        Self::new()
    }
}

impl Finder {
    pub fn new() -> Self {
        let (requests, waiting) = mpsc::channel(WAITING);
        Self {
            query: String::new(),
            seq: 0,
            rows: Vec::new(),
            selected: 0,
            offset: 0,
            index: IndexState::Loading,
            notice: None,
            query_error: None,
            scanning: false,
            to_copy: None,
            to_reveal: None,
            release_focus: false,
            requests,
            waiting: Some(waiting),
        }
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.get(self.selected)
    }

    fn send(&self, request: Request) {
        // A full queue or a job that ended: nothing to wait for.
        let _ = self.requests.try_send(request);
    }

    fn touched(&mut self) {
        self.notice = None;
    }

    pub fn type_char(&mut self, c: char) {
        self.touched();
        if c.is_control() {
            return;
        }
        if self.query.len() + c.len_utf8() > MAX_QUERY_BYTES {
            self.query_error = Some(QueryError::TooLong);
            return;
        }
        self.query.push(c);
        self.search();
    }

    pub fn backspace(&mut self) {
        self.touched();
        self.query.pop();
        self.search();
    }

    pub fn clear_line(&mut self) {
        self.touched();
        self.query.clear();
        self.search();
    }

    /// `Esc`: clears the line; with nothing to clear, asks to go back to the list of modules.
    pub fn escape(&mut self) {
        if self.query.is_empty() {
            self.touched();
            self.release_focus = true;
        } else {
            self.clear_line();
        }
    }

    /// Asks the job for the results of what is typed. A question that is not one (nothing, too long, too
    /// many words) has none, and no answer that is on its way to an older one is taken.
    fn search(&mut self) {
        self.seq += 1;
        self.query_error = None;
        match Query::parse(&self.query) {
            Ok(_) => self.send(Request::Search {
                seq: self.seq,
                text: self.query.clone(),
            }),
            Err(error) => {
                if error != QueryError::Empty {
                    self.query_error = Some(error);
                }
                self.rows.clear();
                self.selected = 0;
                self.offset = 0;
            }
        }
    }

    pub fn move_by(&mut self, rows: isize) {
        self.touched();
        let last = self.rows.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(rows).min(last);
    }

    /// `Ctrl-Y`: the path under the cursor is looked at again, and offered to the clipboard if it is
    /// still what the index said.
    pub fn ask_copy(&mut self) {
        self.ask_check(Then::Copy);
    }

    /// `Enter`: the same look, and if it is still what the index said, the path is offered to be shown in
    /// its folder.
    pub fn ask_reveal(&mut self) {
        self.ask_check(Then::Reveal);
    }

    fn ask_check(&mut self, then: Then) {
        self.touched();
        if let Some(row) = self.selected_row() {
            self.send(Request::Check {
                path: row.path.clone(),
                kind: row.kind,
                then,
            });
        }
    }

    /// `Ctrl-R`: a pass now, unless one that was asked for has not ended.
    pub fn ask_scan(&mut self) {
        self.touched();
        if !self.scanning {
            self.send(Request::Scan);
        }
    }

    /// What the job says.
    pub fn apply(&mut self, message: Message) {
        let Ok(message) = message.downcast::<FromJob>() else {
            return;
        };
        match *message {
            FromJob::Index(state) => self.index_is(state),
            FromJob::Results { seq, rows } => {
                if seq == self.seq {
                    self.rows = rows;
                    self.selected = self.selected.min(self.rows.len().saturating_sub(1));
                }
            }
            FromJob::Checked {
                absolute,
                verdict,
                then,
            } => match (verdict, then) {
                (Verdict::Present, Then::Copy) => {
                    self.notice = Some(Notice::Copied(absolute.clone()));
                    self.to_copy = Some(absolute);
                }
                (Verdict::Present, Then::Reveal) => self.to_reveal = Some(PathBuf::from(absolute)),
                (Verdict::Gone, _) => self.notice = Some(Notice::Gone),
                (Verdict::Changed, _) => self.notice = Some(Notice::Changed),
            },
            FromJob::ScanStarted(Ok(())) => {
                self.scanning = true;
                self.notice = Some(Notice::ScanStarted);
            }
            FromJob::ScanStarted(Err(error)) => {
                self.scanning = false;
                self.notice = Some(Notice::ScanFailed(error));
            }
        }
    }

    /// A new index: what is typed is asked again of it, and a pass that was waited for has ended.
    fn index_is(&mut self, state: IndexState) {
        if self.scanning && matches!(state, IndexState::Ready(_)) {
            self.scanning = false;
            self.notice = Some(Notice::IndexUpdated);
        }
        self.index = state;
        if !self.query.is_empty() {
            self.search();
        }
    }

    /// The text to copy, once. Reading it clears it.
    pub fn take_copy(&mut self) -> Option<String> {
        self.to_copy.take()
    }

    /// The full path to show in its folder, once. Reading it clears it.
    pub fn take_reveal(&mut self) -> Option<PathBuf> {
        self.to_reveal.take()
    }

    /// Whether `Esc` asked to go back to the list of modules. Reading it clears the request.
    pub fn take_release(&mut self) -> bool {
        std::mem::take(&mut self.release_focus)
    }
}

#[cfg(test)]
mod answers_tests;
#[cfg(test)]
mod reveal_tests;
#[cfg(test)]
mod tests;
