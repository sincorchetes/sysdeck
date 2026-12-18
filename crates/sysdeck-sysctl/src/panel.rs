//! The Kernel panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, path::PathBuf};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::sysctl::{Settings, insert, is_name, split_line};
use sysdeck_panel::{Focus, Job, LineForm, LineOutcome, PanelView, ShortcutGroup};

use crate::{
    ID, draw,
    job::{self, Profile, Request, Snapshot},
    nixos, shortcuts,
};

/// What a line being typed is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asking {
    Name,
    Path,
    Setting,
}

pub(crate) enum Modal {
    Line(Asking, LineForm),
    /// A request waiting for a yes, with its question.
    Confirm(String, Request),
}

#[derive(Default)]
pub struct SysctlPanel {
    pub(crate) declarative: bool,
    pub(crate) data: Option<Snapshot>,
    pub(crate) cursor: usize,
    /// The setting under the cursor while a profile is open.
    pub(crate) open: Option<usize>,
    pub(crate) modal: Option<Modal>,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

impl SysctlPanel {
    pub fn new() -> Self {
        Self {
            declarative: std::path::Path::new("/etc/NIXOS").exists(),
            ..Self::default()
        }
    }

    pub(crate) fn profiles(&self) -> &[Profile] {
        self.data.as_ref().map_or(&[], |d| &d.profiles)
    }

    pub(crate) fn selected(&self) -> Option<&Profile> {
        self.profiles().get(self.cursor)
    }

    fn start(&mut self, request: Request) -> Vec<Job> {
        self.busy = true;
        self.note = Some(t!("working").into_owned());
        vec![job::job(request)]
    }

    fn move_cursor(&mut self, delta: isize) {
        let settings = self.selected().map_or(0, |p| p.settings.len());
        let profiles = self.profiles().len();
        let (cursor, len) = match &mut self.open {
            Some(row) => (row, settings),
            None => (&mut self.cursor, profiles),
        };
        *cursor = cursor
            .saturating_add_signed(delta)
            .min(len.saturating_sub(1));
    }

    fn work_key(&mut self, code: KeyCode) -> Vec<Job> {
        self.note = None;
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => self.open = None,
            KeyCode::Enter | KeyCode::Right if self.selected().is_some() => {
                self.open.get_or_insert(0);
            }
            KeyCode::Char('r') if !self.busy => return self.start(Request::Load),
            KeyCode::Char('a' | 'c' | 'n' | 'i' | 's' | 'x') if !self.busy => self.change(code),
            _ => {}
        }
        vec![]
    }

    /// The keys that lead to a box: a line to type or a question.
    fn change(&mut self, code: KeyCode) {
        let Some(profile) = self.selected().cloned() else {
            return;
        };
        let name = profile.name.as_str();
        let line = |asking, title: Cow<'_, str>, question: Cow<'_, str>| {
            Some(Modal::Line(asking, LineForm::new(title, question)))
        };
        self.modal = match code {
            KeyCode::Char('a' | 'c') if self.declarative => {
                self.note = Some(t!("declarative").into_owned());
                None
            }
            KeyCode::Char('a') => {
                let question = t!("ask_apply", name = name, count = profile.settings.len());
                let request = Request::Apply(profile.name.clone(), profile.settings.clone());
                Some(Modal::Confirm(question.into_owned(), request))
            }
            KeyCode::Char('c') => Some(Modal::Confirm(
                t!("ask_clear").into_owned(),
                Request::Apply("none".to_owned(), Settings::new()),
            )),
            KeyCode::Char('n') => line(Asking::Name, t!("new_title"), t!("ask_name", from = name)),
            KeyCode::Char('i') => line(Asking::Path, t!("import_title"), t!("ask_path")),
            KeyCode::Char('s' | 'x') if profile.builtin => {
                self.note = Some(t!("builtin_fixed").into_owned());
                None
            }
            KeyCode::Char('s') if self.open.is_some() => {
                line(Asking::Setting, name.into(), t!("ask_setting"))
            }
            KeyCode::Char('x') => Some(self.removal(&profile)),
            _ => None,
        };
    }

    /// Removing the setting under the cursor of an open profile, or the profile.
    fn removal(&self, profile: &Profile) -> Modal {
        let key = self.open.and_then(|row| profile.settings.keys().nth(row));
        match key {
            Some(key) => {
                let mut settings = profile.settings.clone();
                settings.remove(key);
                let question = t!("ask_remove", key = key, name = profile.name);
                let request = Request::Save(profile.name.clone(), settings, profile.seen.clone());
                Modal::Confirm(question.into_owned(), request)
            }
            None => Modal::Confirm(
                t!("ask_delete", name = profile.name).into_owned(),
                Request::Delete(profile.name.clone(), profile.seen.clone()),
            ),
        }
    }

    fn modal_key(&mut self, code: KeyCode) -> Vec<Job> {
        match self.modal.take() {
            Some(Modal::Confirm(_, request)) if code == KeyCode::Char('y') => self.start(request),
            Some(Modal::Line(asking, mut form)) => match form.handle_key(code) {
                LineOutcome::Cancelled => vec![],
                LineOutcome::Open => {
                    self.modal = Some(Modal::Line(asking, form));
                    vec![]
                }
                LineOutcome::Submit(text) => match self.request(asking, &text) {
                    Ok(request) => self.start(request),
                    Err(reason) => {
                        self.note = Some(reason);
                        self.modal = Some(Modal::Line(asking, form));
                        vec![]
                    }
                },
            },
            _ => vec![],
        }
    }

    /// What a typed line asks for, or why it cannot.
    fn request(&self, asking: Asking, text: &str) -> Result<Request, String> {
        let profile = self.selected().ok_or_else(|| t!("bad_name").into_owned())?;
        match asking {
            Asking::Path => Ok(Request::Import(expand_home(text))),
            Asking::Name => {
                let taken = self.profiles().iter().any(|p| p.name == text);
                if !is_name(text) || taken {
                    return Err(t!("bad_name").into_owned());
                }
                Ok(Request::Create(text.to_owned(), profile.settings.clone()))
            }
            Asking::Setting => {
                let mut settings = profile.settings.clone();
                let taken =
                    split_line(text).is_some_and(|(key, value)| insert(&mut settings, &key, value));
                if !taken {
                    return Err(t!("bad_setting").into_owned());
                }
                Ok(Request::Save(
                    profile.name.clone(),
                    settings,
                    profile.seen.clone(),
                ))
            }
        }
    }
}

fn expand_home(text: &str) -> PathBuf {
    match (text.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(text),
    }
}

impl PanelView for SysctlPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f1de}"
    }

    fn help(&self) -> Cow<'static, str> {
        if self.open.is_some() {
            t!("help_profile")
        } else {
            t!("help")
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcuts::groups()
    }

    fn on_open(&mut self) -> Vec<Job> {
        vec![job::job(Request::Load)]
    }

    fn captures_text(&self) -> bool {
        self.modal.is_some() || self.open.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.modal.is_some() {
            return self.modal_key(code);
        }
        self.work_key(code)
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(snapshot) = message.downcast::<Snapshot>() else {
            return;
        };
        self.busy = false;
        self.note = snapshot.note.clone();
        self.cursor = self.cursor.min(snapshot.profiles.len().saturating_sub(1));
        self.data = Some(*snapshot);
        let settings = self.selected().map_or(0, |p| p.settings.len());
        self.open = self.open.map(|row| row.min(settings.saturating_sub(1)));
    }

    fn nixos(&self) -> Option<String> {
        nixos::lines(self.selected()?).filter(|_| self.declarative)
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
