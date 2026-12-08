//! The panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, PanelView, Shortcut, ShortcutGroup};

use crate::{
    ID,
    bus::{self, Action, Failure, Reading},
    draw,
    model::Link,
    netplan::{self, NetplanView},
};

#[derive(Default)]
pub struct NetworkdPanel {
    pub(crate) links: Option<Result<Vec<Link>, Failure>>,
    pub(crate) cursor: usize,
    /// An action waiting for a yes.
    pub(crate) asking: Option<Action>,
    /// netplan's interfaces, while they are being managed.
    pub(crate) netplan: Option<NetplanView>,
    pub(crate) busy: bool,
    pub(crate) note: Option<String>,
}

impl NetworkdPanel {
    pub(crate) fn rows(&self) -> &[Link] {
        match &self.links {
            Some(Ok(links)) => links,
            _ => &[],
        }
    }

    pub(crate) fn selected(&self) -> Option<&Link> {
        self.rows().get(self.cursor)
    }

    fn netplan_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(view) = &mut self.netplan else {
            return vec![];
        };
        match view.handle_key(code) {
            netplan::Step::Stay => vec![],
            netplan::Step::Ask(request) => vec![netplan::job::job(request)],
            netplan::Step::Close => {
                self.netplan = None;
                self.start(None)
            }
        }
    }

    fn start(&mut self, action: Option<Action>) -> Vec<Job> {
        self.busy = true;
        vec![bus::job(action)]
    }
}

impl PanelView for NetworkdPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f233}"
    }

    fn help(&self) -> Cow<'static, str> {
        if self.netplan.is_some() {
            return t!("netplan.help");
        }
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        let keys = [
            ("j/k", "keys.select"),
            ("c", "keys.reconfigure"),
            ("n", "keys.renew"),
            ("R", "keys.reload"),
            ("r", "keys.read"),
            ("p", "keys.netplan"),
        ];
        let list = keys
            .iter()
            .map(|(key, words)| Shortcut::new(*key, t!(*words)))
            .collect();
        vec![ShortcutGroup::new(t!("title"), list)]
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.start(None)
    }

    fn captures_text(&self) -> bool {
        self.asking.is_some() || self.netplan.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.netplan.is_some() {
            return self.netplan_key(code);
        }
        if let Some(action) = self.asking.take() {
            if code == KeyCode::Char('y') {
                return self.start(Some(action));
            }
            return vec![];
        }
        self.note = None;
        let index = self.selected().map(|l| l.index);
        match code {
            KeyCode::Char('j') | KeyCode::Down => {
                let last = self.rows().len().saturating_sub(1);
                self.cursor = (self.cursor + 1).min(last);
            }
            KeyCode::Char('k') | KeyCode::Up => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Char('r') if !self.busy => return self.start(None),
            KeyCode::Char('p') => {
                self.netplan = Some(NetplanView::default());
                return vec![netplan::job::job(netplan::Request::Read)];
            }
            KeyCode::Char('c') if !self.busy => self.asking = index.map(Action::Reconfigure),
            KeyCode::Char('n') if !self.busy => self.asking = index.map(Action::Renew),
            KeyCode::Char('R') if !self.busy && index.is_some() => {
                self.asking = Some(Action::Reload);
            }
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let message = match message.downcast::<netplan::Answer>() {
            Ok(answer) => {
                if let Some(view) = &mut self.netplan {
                    view.apply(*answer);
                }
                return;
            }
            Err(other) => other,
        };
        let Ok(reading) = message.downcast::<Reading>() else {
            return;
        };
        self.busy = false;
        self.note = reading.done.map(|done| match done {
            Ok(()) => t!("done").into_owned(),
            Err(reason) => t!("failed", reason = reason).into_owned(),
        });
        self.links = Some(reading.links);
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        match &self.netplan {
            Some(view) => view.draw(frame, area),
            None => draw::draw(self, frame, area),
        }
    }
}

#[cfg(test)]
mod tests;
