//! The panel as the shell sees it: its names, its keys, the mouse and what the job tells it.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_packagekit_view::Activity;
use sysdeck_panel::{Focus, Job, PanelView, Shortcut, ShortcutGroup};

use super::{PackagesPanel, Stage};
use crate::{
    ID, draw,
    job::{self, Message, Request},
};

impl PanelView for PackagesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f1b2}"
    }

    fn help(&self) -> Cow<'static, str> {
        if self.repos.is_some() && self.whole() {
            t!("help_repos_only")
        } else if self.repos.is_some() {
            t!("help_repos")
        } else {
            t!("help")
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![
            ShortcutGroup::new(
                t!("keys_list"),
                vec![
                    Shortcut::new("j/k PgUp/PgDn", t!("key_move")),
                    Shortcut::new("/", t!("key_search")),
                    Shortcut::new("a", t!("key_installed")),
                    Shortcut::new("Enter", t!("key_open")),
                    Shortcut::new("Space", t!("key_mark")),
                    Shortcut::new("i / x", t!("key_change_marked")),
                    Shortcut::new("m", t!("key_only_marked")),
                    Shortcut::new("u", t!("key_clear_marks")),
                    Shortcut::new("o", t!("key_origin")),
                    Shortcut::new("f", t!("key_file")),
                    Shortcut::new("r", t!("key_reload")),
                    Shortcut::new("R", t!("key_repos")),
                ],
            ),
            ShortcutGroup::new(
                t!("keys_package"),
                vec![
                    Shortcut::new("j/k", t!("key_version")),
                    Shortcut::new("PgUp/PgDn", t!("key_text")),
                    Shortcut::new("i", t!("key_install")),
                    Shortcut::new("x", t!("key_remove")),
                    Shortcut::new("c", t!("key_cancel")),
                    Shortcut::new("Esc", t!("key_close")),
                ],
            ),
            ShortcutGroup::new(
                t!("keys_repos"),
                vec![
                    Shortcut::new("Space", t!("key_toggle")),
                    Shortcut::new("n", t!("key_add_repo")),
                    Shortcut::new("e", t!("key_edit_repo")),
                    Shortcut::new("x", t!("key_remove_repo")),
                    Shortcut::new("r", t!("key_reload")),
                    Shortcut::new("Esc", t!("key_close")),
                ],
            ),
        ]
    }

    /// PackageKit is only asked once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(requests) = self.waiting.take() else {
            return vec![];
        };
        self.send(Request::Daemon);
        self.show(self.query.clone());
        vec![job::job(Arc::clone(&self.source), requests)]
    }

    /// While a search is typed, or a package, a question or an outcome is open, every key is
    /// part of it.
    fn captures_text(&self) -> bool {
        self.typing.is_some()
            || self.file_box.is_some()
            || matches!(self.stage, Stage::Untrusted(..))
            || self.picker.is_some()
            || self.adding.is_some()
            || self.editing.is_some()
            || ((self.open.is_some() || self.repos.is_some()) && self.activity.is_none())
            || matches!(self.stage, Stage::Confirming(..) | Stage::ByHand(_))
            || self.activity.as_ref().is_some_and(Activity::is_finished)
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if matches!(self.stage, Stage::Untrusted(..)) {
            self.type_in_untrusted(code);
        } else if matches!(self.stage, Stage::Confirming(..) | Stage::ByHand(_)) {
            self.answer(code);
        } else if self.activity.is_some() {
            self.type_in_activity(code);
        } else if self.stage == Stage::Idle {
            self.notice = None;
            if self.file_box.is_some() {
                self.type_in_file_box(code);
            } else if self.picker.is_some() {
                self.type_in_picker(code);
            } else if self.typing.is_some() {
                self.type_in_search(code);
            } else if self.editing.is_some() {
                self.type_in_edit(code);
            } else if self.adding.is_some() {
                self.type_in_add(code);
            } else if self.repos.is_some() {
                self.type_in_repos(code);
            } else if self.open.is_some() {
                self.type_in_open(code);
            } else {
                self.type_in_list(code);
            }
        }
        vec![]
    }

    fn open_package_file(&mut self, path: &str) -> Option<Vec<Job>> {
        self.pending_file = Some(path.to_owned());
        self.install_pending();
        Some(vec![])
    }

    fn take_command(&mut self) -> Option<String> {
        self.command.take()
    }

    fn wants_mouse(&self) -> bool {
        self.stage == Stage::Idle || self.activity.is_some()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        let lines: isize = match mouse.kind {
            MouseEventKind::ScrollDown => 3,
            MouseEventKind::ScrollUp => -3,
            _ => return vec![],
        };
        if let Some(activity) = &mut self.activity {
            activity.scroll(-lines);
        } else if self.picker.is_some() {
            self.step_picker(lines);
        } else if let Some(repos) = &mut self.repos {
            repos.step(lines);
        } else if self.open.is_none() {
            self.step(lines);
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Daemon(Ok(daemon)) => {
                self.daemon = Some(daemon);
                self.install_pending();
            }
            Message::Daemon(Err(error)) => self.fail(&error),
            Message::List { query, result } => self.take_list(&query, result),
            Message::About { id, result } => self.take_about(&id, result),
            Message::Repos(result) => self.take_repos(result),
            Message::AptRepos(entries) => self.take_apt(entries),
            Message::File { path, result } => self.take_file(path, result),
            Message::Key(result) => self.take_key(result),
            Message::Section { id, result } => self.take_section(&id, result),
            Message::Plan { act, result } => self.take_plan(&act, result),
            Message::Event(event) => {
                if let Some(activity) = &mut self.activity {
                    activity.take(event);
                }
            }
            Message::Done(result) => self.take_done(&result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}
