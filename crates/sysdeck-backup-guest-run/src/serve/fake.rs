//! A connection that says what it is told to and keeps what the server did with it.

use std::collections::VecDeque;

use crate::wire::{Line, Wire, WireError};

pub struct FakeWire {
    uid: Option<u32>,
    reads: VecDeque<Result<Line, WireError>>,
    /// Something is waiting to be read right now.
    pub pipelined: bool,
    /// The lines that the server wrote, without their `\n`.
    pub written: Vec<String>,
    /// How long the server gave itself for each read.
    pub budgets: Vec<u64>,
    /// The writes that fail, counted from 0.
    fail_writes: Vec<usize>,
    attempts: usize,
}

impl FakeWire {
    pub fn from_uid(uid: u32) -> Self {
        Self {
            uid: Some(uid),
            reads: VecDeque::new(),
            pipelined: false,
            written: Vec::new(),
            budgets: Vec::new(),
            fail_writes: Vec::new(),
            attempts: 0,
        }
    }

    pub fn unknown_peer() -> Self {
        Self {
            uid: None,
            ..Self::from_uid(0)
        }
    }

    pub fn says(mut self, line: &str) -> Self {
        self.reads.push_back(Ok(Line::Text(line.to_owned())));
        self
    }

    pub fn then(mut self, read: Result<Line, WireError>) -> Self {
        self.reads.push_back(read);
        self
    }

    pub fn fails_to_write(mut self, attempt: usize) -> Self {
        self.fail_writes.push(attempt);
        self
    }
}

impl Wire for FakeWire {
    fn peer_uid(&self) -> Option<u32> {
        self.uid
    }

    /// What is not scripted is the end of the connection.
    fn read_line(&mut self, within_ms: u64) -> Result<Line, WireError> {
        self.budgets.push(within_ms);
        self.reads.pop_front().unwrap_or(Ok(Line::Eof))
    }

    fn pending(&mut self) -> bool {
        self.pipelined
    }

    fn write_line(&mut self, text: &str, _within_ms: u64) -> Result<(), WireError> {
        let attempt = self.attempts;
        self.attempts += 1;
        if self.fail_writes.contains(&attempt) {
            return Err(WireError::Io);
        }
        self.written.push(text.to_owned());
        Ok(())
    }
}
