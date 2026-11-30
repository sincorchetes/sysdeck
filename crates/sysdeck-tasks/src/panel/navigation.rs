//! The keys of the process view: moving the highlight, opening and closing the detail.

use crossterm::event::KeyCode;

use super::TasksPanel;
use crate::scope::{Command, ScopeReport};

impl TasksPanel {
    /// A key in the process view while neither the filter nor a detail has the keyboard.
    pub(super) fn process_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => {
                if self.processes.open_detail() {
                    self.scroll.reset();
                }
            }
            KeyCode::Char('a') => self.command(Command::ShowAll),
            KeyCode::Char('o') => self.command(Command::ShowOwn),
            other => {
                self.processes.navigate(other);
            }
        }
    }

    /// Tells the process job what to read. If it is not running, or is not keeping up,
    /// the key does nothing: the user can press it again.
    fn command(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.try_send(command);
        }
    }

    /// The job reads other processes now: what the list and the detail showed is old.
    pub(super) fn change_scope(&mut self, report: ScopeReport) {
        self.processes.scope = report.scope;
        self.processes.note = report.note;
        self.processes.detail = None;
        self.reset_position();
    }

    /// A key while a detail is open: a back key closes it, the scrolling keys scroll it.
    pub(super) fn detail_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc
            | KeyCode::Enter
            | KeyCode::Left
            | KeyCode::Char('h')
            | KeyCode::Char('q') => {
                self.processes.detail = None;
                self.scroll.reset();
            }
            other => {
                self.scroll.handle_key(other);
            }
        }
    }
}
