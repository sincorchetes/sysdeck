//! The panel as the shell sees it: its names, its keys, the mouse and what the job tells it.

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_packagekit_view::Activity;
use sysdeck_panel::{Focus, Job, PAGE, PanelView, Shortcut, ShortcutGroup};

use super::{Stage, State, UpdatesPanel};
use crate::{
    ID, draw,
    job::{self, Message},
};

impl PanelView for UpdatesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f019}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_updates"),
            vec![
                Shortcut::new("j/k PgUp/PgDn", t!("key_move")),
                Shortcut::new("Space", t!("key_mark")),
                Shortcut::new("a", t!("key_all")),
                Shortcut::new("Enter", t!("key_detail")),
                Shortcut::new("u", t!("key_update")),
                Shortcut::new("d", t!("key_offline")),
                Shortcut::new("x", t!("key_unschedule")),
                Shortcut::new("r", t!("key_refresh")),
                Shortcut::new("s", t!("key_security")),
                Shortcut::new("c", t!("key_cancel")),
            ],
        )]
    }

    /// PackageKit is only asked once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(requests) = self.waiting.take() else {
            return vec![];
        };
        self.read();
        vec![job::job(Arc::clone(&self.source), requests)]
    }

    /// While the detail, the question or what was just done is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.detail.is_some()
            || matches!(
                self.stage,
                Stage::Confirming(_) | Stage::AskingUnschedule | Stage::ByHand
            )
            || self.activity.as_ref().is_some_and(Activity::is_finished)
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.stage == Stage::ByHand {
            self.answer_by_hand(code);
            return vec![];
        }
        if self.stage == Stage::AskingUnschedule {
            self.answer_unschedule(code);
            return vec![];
        }
        if matches!(self.stage, Stage::Confirming(_)) {
            self.answer(code);
            return vec![];
        }
        if self.detail.is_some() {
            self.type_in_detail(code);
            return vec![];
        }
        if self.activity.is_some() {
            self.type_in_activity(code);
            return vec![];
        }
        if self.stage != Stage::Idle {
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::PageUp => self.step(-isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::Home | KeyCode::Char('g') => self.selected = 0,
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.visible().len().saturating_sub(1);
            }
            KeyCode::Char(' ' | 'a') if self.whole() => self.refuse_marking(),
            KeyCode::Char(' ') => self.mark_current(),
            KeyCode::Char('a') => self.mark_all(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                self.open_detail();
            }
            KeyCode::Char('s') => {
                self.security_only = !self.security_only;
                self.selected = 0;
            }
            KeyCode::Char('u') => self.start_update(false),
            KeyCode::Char('d') => self.start_update(true),
            KeyCode::Char('x') => self.ask_to_unschedule(),
            // Before there is a list, `r` looks again at whether PackageKit is there.
            KeyCode::Char('r') if self.state != State::Ready => self.read(),
            KeyCode::Char('r') => self.start_refresh(),
            _ => {}
        }
        vec![]
    }

    fn take_command(&mut self) -> Option<String> {
        self.command.take()
    }

    fn wants_mouse(&self) -> bool {
        matches!(self.stage, Stage::Idle) || self.activity.is_some()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if let Some(activity) = &mut self.activity {
            match mouse.kind {
                MouseEventKind::ScrollDown => activity.scroll(-3),
                MouseEventKind::ScrollUp => activity.scroll(3),
                _ => {}
            }
            return vec![];
        }
        if self.detail.is_some() {
            return vec![];
        }
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(3),
            MouseEventKind::ScrollUp => self.step(-3),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Daemon(Ok(daemon)) => self.daemon = Some(daemon),
            Message::Daemon(Err(error)) => self.fail(&error),
            Message::Updates(result) => self.take_updates(result),
            Message::Detail { id, result } => self.take_detail(&id, result),
            Message::Plan { ids, result } => self.take_plan(&ids, result),
            Message::Offline(result) => self.take_offline(result),
            Message::Event(event) => {
                if let Some(activity) = &mut self.activity {
                    activity.take(event);
                }
            }
            Message::Done { work, result } => self.take_done(work, result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}
