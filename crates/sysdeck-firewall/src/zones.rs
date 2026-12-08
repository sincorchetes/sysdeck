//! Managing firewalld's zones: what is shown and what each key does. Every request that
//! may ask for a password comes from a key press here.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome, Load};

pub mod bus;
mod draw;
pub mod job;
pub mod model;

pub use bus::Failure;
pub use job::{Answer, Request};
use model::{Change, Entry, Port, Zones};

/// A box over the view, waiting for the user.
pub(crate) enum Modal {
    AddService(LineForm),
    AddPort(LineForm),
    Confirm(Change),
}

/// The zone that is open, and what it lets in.
pub(crate) struct Open {
    pub(crate) zone: String,
    pub(crate) entries: Load<Vec<Entry>, Failure>,
    pub(crate) cursor: usize,
}

pub struct ZonesView {
    /// A declarative system keeps its firewall in the configuration: nothing is changed.
    pub(crate) declarative: bool,
    pub(crate) zones: Load<Zones, Failure>,
    pub(crate) cursor: usize,
    pub(crate) open: Option<Open>,
    pub(crate) modal: Option<Modal>,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

/// What a key asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Ask(Request),
    Close,
}

impl ZonesView {
    pub fn new(declarative: bool) -> Self {
        Self {
            declarative,
            zones: Load::Loading,
            cursor: 0,
            open: None,
            modal: None,
            busy: false,
            note: None,
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Step {
        if self.modal.is_some() {
            return self.modal_key(code);
        }
        self.note = None;
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => return self.back(),
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::Char('r') => return self.reload(),
            _ if self.open.is_some() => self.entry_key(code),
            _ => return self.zone_key(code),
        }
        Step::Stay
    }

    fn back(&mut self) -> Step {
        match self.open.take() {
            Some(_) => Step::Stay,
            None => Step::Close,
        }
    }

    fn move_cursor(&mut self, delta: isize) {
        let (cursor, len) = match &mut self.open {
            Some(open) => {
                let len = match &open.entries {
                    Load::Ready(entries) => entries.len(),
                    _ => 0,
                };
                (&mut open.cursor, len)
            }
            None => {
                let len = match &self.zones {
                    Load::Ready(zones) => zones.zones.len(),
                    _ => 0,
                };
                (&mut self.cursor, len)
            }
        };
        *cursor = cursor
            .saturating_add_signed(delta)
            .min(len.saturating_sub(1));
    }

    fn reload(&mut self) -> Step {
        match &mut self.open {
            Some(open) => {
                open.entries = Load::Loading;
                Step::Ask(Request::Contents(open.zone.clone()))
            }
            None => {
                self.zones = Load::Loading;
                Step::Ask(Request::Zones)
            }
        }
    }

    fn selected_zone(&self) -> Option<String> {
        match &self.zones {
            Load::Ready(zones) => zones.zones.get(self.cursor).map(|z| z.name.clone()),
            _ => None,
        }
    }

    fn zone_key(&mut self, code: KeyCode) -> Step {
        let Some(zone) = self.selected_zone() else {
            return Step::Stay;
        };
        match code {
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                self.open = Some(Open {
                    zone: zone.clone(),
                    entries: Load::Loading,
                    cursor: 0,
                });
                return Step::Ask(Request::Contents(zone));
            }
            KeyCode::Char('D') if self.may_change() => {
                self.modal = Some(Modal::Confirm(Change::SetDefault { zone }));
            }
            _ => {}
        }
        Step::Stay
    }

    fn entry_key(&mut self, code: KeyCode) {
        if !matches!(code, KeyCode::Char('s' | 'p' | 'x')) || !self.may_change() {
            return;
        }
        let Some(open) = &self.open else { return };
        let Load::Ready(entries) = &open.entries else {
            return;
        };
        let title = t!("zones.add_title", zone = open.zone);
        self.modal = match code {
            KeyCode::Char('s') => Some(Modal::AddService(LineForm::new(
                title,
                t!("zones.ask_service"),
            ))),
            KeyCode::Char('p') => Some(Modal::AddPort(LineForm::new(title, t!("zones.ask_port")))),
            _ => entries.get(open.cursor).map(|entry| {
                Modal::Confirm(Change::Remove {
                    zone: open.zone.clone(),
                    entry: entry.clone(),
                })
            }),
        };
    }

    /// Whether a change may be asked for now, saying why when it may not.
    fn may_change(&mut self) -> bool {
        if self.declarative {
            self.note = Some(t!("zones.declarative").into_owned());
        }
        !self.declarative && !self.busy
    }

    fn modal_key(&mut self, code: KeyCode) -> Step {
        match self.modal.take() {
            Some(Modal::Confirm(change)) if code == KeyCode::Char('y') => {
                self.busy = true;
                self.note = Some(t!("zones.applying").into_owned());
                return Step::Ask(Request::Apply(change));
            }
            Some(Modal::AddService(form)) => self.typed(form, code, Modal::AddService),
            Some(Modal::AddPort(form)) => self.typed(form, code, Modal::AddPort),
            _ => {}
        }
        Step::Stay
    }

    fn typed(&mut self, mut form: LineForm, code: KeyCode, again: fn(LineForm) -> Modal) {
        let text = match form.handle_key(code) {
            LineOutcome::Open => return self.modal = Some(again(form)),
            LineOutcome::Cancelled => return,
            LineOutcome::Submit(text) => text,
        };
        let service = matches!(again(LineForm::new("", "")), Modal::AddService(_));
        let entry = if service {
            self.known_service(&text).then_some(Entry::Service(text))
        } else {
            Port::parse(&text).map(Entry::Port)
        };
        match (entry, &self.open) {
            (Some(entry), Some(open)) => {
                let zone = open.zone.clone();
                self.note = None;
                self.modal = Some(Modal::Confirm(Change::Add { zone, entry }));
            }
            _ => {
                let key = if service {
                    "zones.unknown_service"
                } else {
                    "zones.bad_port"
                };
                self.note = Some(t!(key).into_owned());
                self.modal = Some(again(form));
            }
        }
    }

    fn known_service(&self, name: &str) -> bool {
        matches!(&self.zones, Load::Ready(z) if z.known_services.iter().any(|s| s == name))
    }

    pub fn apply(&mut self, answer: Answer) {
        match answer {
            Answer::Zones(Ok(zones)) => {
                self.cursor = self.cursor.min(zones.zones.len().saturating_sub(1));
                self.zones = Load::Ready(zones);
            }
            Answer::Zones(Err(failure)) => self.zones = Load::Failed(failure),
            Answer::Contents(zone, got) => {
                // An answer for a zone that is no longer open is dropped.
                if let Some(open) = self.open.as_mut().filter(|o| o.zone == zone) {
                    open.entries = match got {
                        Ok(entries) => Load::Ready(entries),
                        Err(failure) => Load::Failed(failure),
                    };
                    open.cursor = 0;
                }
            }
            Answer::Applied(change, done) => self.applied(change, done),
        }
    }

    /// Shows what was done without reading again, which could ask for a password.
    fn applied(&mut self, change: Change, done: Result<(), Failure>) {
        self.busy = false;
        self.note = Some(match &done {
            Ok(()) => t!("zones.done").into_owned(),
            Err(failure) => draw::failure_text(failure),
        });
        if !matches!(done, Ok(()) | Err(Failure::NotSaved(_))) {
            return;
        }
        let (zone, entry, added) = match change {
            Change::SetDefault { zone } => {
                if let Load::Ready(zones) = &mut self.zones {
                    zones.default = zone;
                }
                return;
            }
            Change::Add { zone, entry } => (zone, entry, true),
            Change::Remove { zone, entry } => (zone, entry, false),
        };
        let Some(open) = self.open.as_mut().filter(|o| o.zone == zone) else {
            return;
        };
        if let Load::Ready(entries) = &mut open.entries {
            entries.retain(|e| *e != entry);
            if added {
                entries.push(entry);
            }
            open.cursor = open.cursor.min(entries.len().saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod tests;
