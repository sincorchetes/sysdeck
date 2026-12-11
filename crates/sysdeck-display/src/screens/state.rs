//! What the panel knows about the monitors and what its keys do with them.

use std::sync::Arc;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome};
use tokio::sync::mpsc;

use super::{
    form,
    job::{Command, Message},
    model::{Compositor, Screen, is_the_last_one_on},
};

const QUEUED_COMMANDS: usize = 8;

pub struct Screens {
    pub list: Vec<Screen>,
    /// The form open, and the monitor it is about.
    pub form: Option<(Screen, OptionForm)>,
    /// Seconds left to keep a change on trial.
    pub trial: Option<u8>,
    pub notice: Option<String>,
    commands: mpsc::Sender<Command>,
    /// The compositor and the commands, until the job takes them.
    waiting: Option<(Arc<dyn Compositor>, mpsc::Receiver<Command>)>,
}

impl Screens {
    /// With no compositor that can be asked there are no monitors to manage.
    pub fn new(compositor: Option<Arc<dyn Compositor>>) -> Self {
        let (commands, receiver) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            list: vec![],
            form: None,
            trial: None,
            notice: None,
            commands,
            waiting: compositor.map(|compositor| (compositor, receiver)),
        }
    }

    pub fn job(&mut self) -> Option<sysdeck_panel::Job> {
        let (compositor, commands) = self.waiting.take()?;
        Some(super::job::job(compositor, commands))
    }

    /// Whether every key is for the form or the trial.
    pub fn is_busy(&self) -> bool {
        self.form.is_some() || self.trial.is_some()
    }

    pub fn open(&mut self, at: usize) {
        if let Some(screen) = self.list.get(at) {
            self.notice = None;
            self.form = Some((screen.clone(), form::open(screen)));
        }
    }

    pub fn refresh(&self) {
        // A full queue means a reading is already asked for.
        let _ = self.commands.try_send(Command::Refresh);
    }

    fn send(&mut self, command: Command) {
        if self.commands.try_send(command).is_err() {
            self.notice = Some(t!("busy").into_owned());
        }
    }

    /// A key while [`Screens::is_busy`].
    pub fn key(&mut self, code: KeyCode) {
        if self.trial.is_some() {
            match code {
                KeyCode::Char('y') => self.send(Command::Keep),
                KeyCode::Char('n') | KeyCode::Esc => self.send(Command::Undo),
                _ => {}
            }
            return;
        }
        let Some((screen, mut open)) = self.form.take() else {
            return;
        };
        match open.handle_key(code) {
            OptionOutcome::Cancelled => return,
            OptionOutcome::Open => {}
            OptionOutcome::Review => self.review(&screen, &mut open),
            OptionOutcome::Apply => {
                if let Ok(settings) = form::read(&open, &screen) {
                    let name = screen.name;
                    self.send(Command::Try { name, settings });
                    return;
                }
            }
        }
        self.form = Some((screen, open));
    }

    fn review(&self, screen: &Screen, open: &mut OptionForm) {
        match form::read(open, screen) {
            Err((row, reason)) => open.refuse(row, reason),
            Ok(wanted) if !wanted.on && is_the_last_one_on(&self.list, &screen.name) => {
                open.refuse(0, t!("last_monitor"));
            }
            Ok(_) => open.ask(t!("ask_try", seconds = super::job::TRIAL_SECONDS)),
        }
    }

    pub fn apply(&mut self, message: Message) {
        match message {
            Message::Screens(list) => self.list = list,
            Message::Trial(left) => self.trial = Some(left),
            Message::Kept => {
                self.trial = None;
                self.notice = Some(t!("kept").into_owned());
            }
            Message::PutBack => {
                self.trial = None;
                self.notice = Some(t!("put_back").into_owned());
            }
            Message::Failed(reason) => {
                self.trial = None;
                self.notice = Some(t!("monitor_failed", error = reason).into_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests;
