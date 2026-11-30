//! The keys of the process view: moving the highlight, opening and closing the detail.

use crossterm::event::KeyCode;

use sysdeck_core::host::{
    priority::{Nice, PriorityError},
    signal::{Signal, SignalError},
};
use sysdeck_panel::Job;

use super::TasksPanel;
use crate::{
    menu::Key,
    nice::NiceOutcome,
    scope::{Command, ScopeReport},
    signals::Outcome,
};

impl TasksPanel {
    /// A key in the process view while neither the filter nor a detail has the keyboard.
    pub(super) fn process_key(&mut self, code: KeyCode) {
        self.processes.forget_outcomes();
        match code {
            KeyCode::Enter => {
                if self.processes.open_detail() {
                    self.scroll.reset();
                }
            }
            KeyCode::Char('K') => {
                self.processes.open_menu();
            }
            KeyCode::Char('N') => {
                self.processes.open_nice_menu();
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
    pub(super) fn command(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.try_send(command);
        }
    }

    /// A key while the menu of signals is open: it moves, closes, or sends.
    pub(super) fn menu_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(menu) = &mut self.processes.menu else {
            return self.nice_menu_key(code);
        };
        match menu.handle_key(code) {
            Key::Nothing => vec![],
            Key::Close => {
                self.processes.menu = None;
                vec![]
            }
            Key::Send(signal) => self.send_signal(signal),
        }
    }

    /// Sends `signal` to the process the menu is open for, and shows what came of it.
    /// If the kernel says the process is another user's, the signals service is asked
    /// instead (a job: it may wait for the password) and tells the panel later.
    fn send_signal(&mut self, signal: Signal) -> Vec<Job> {
        let Some(menu) = self.processes.menu.take() else {
            return vec![];
        };
        let result = self.sender.send(&menu.target, signal);
        if result == Err(SignalError::NotPermitted) {
            return vec![self.escalator.job(menu.target, signal)];
        }
        self.processes.outcome = Some(Outcome {
            target: menu.target,
            signal,
            result,
        });
        vec![]
    }

    /// A key while the menu of nicenesses is open: it moves, closes, or changes the
    /// niceness.
    fn nice_menu_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(menu) = &mut self.processes.nice_menu else {
            return vec![];
        };
        match menu.handle_key(code) {
            Key::Nothing => vec![],
            Key::Close => {
                self.processes.nice_menu = None;
                vec![]
            }
            Key::Send(nice) => self.set_nice(nice),
        }
    }

    /// Sets `nice` on the process the menu is open for, and shows what came of it. If the
    /// kernel refuses (a lower niceness, or another user's process), the priority service
    /// is asked instead (a job: it may wait for the password) and tells the panel later.
    fn set_nice(&mut self, nice: Nice) -> Vec<Job> {
        let Some(menu) = self.processes.nice_menu.take() else {
            return vec![];
        };
        let result = self.nice_setter.set(&menu.target, nice);
        if result == Err(PriorityError::NotPermitted) {
            return vec![self.nice_escalator.job(menu.target, nice)];
        }
        self.processes.nice_outcome = Some(NiceOutcome {
            target: menu.target,
            nice,
            result,
        });
        vec![]
    }

    /// The job reads other processes now: what the list and the detail showed is old.
    pub(super) fn change_scope(&mut self, report: ScopeReport) {
        self.processes.scope = report.scope;
        self.processes.note = report.note;
        self.processes.detail = None;
        self.processes.menu = None;
        self.processes.nice_menu = None;
        self.processes.forget_outcomes();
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
