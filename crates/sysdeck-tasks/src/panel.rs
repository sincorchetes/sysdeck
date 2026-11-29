//! The Tasks panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::usage::UnitUsage;
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll};

use crate::{
    ID, draw, job,
    sort::{self, SortKey},
};

/// What the background job tells the panel.
#[derive(Debug)]
pub enum Message {
    Usage(Result<Vec<UnitUsage>, String>),
}

pub struct TasksPanel {
    /// The services, already sorted by `sort`.
    pub(crate) usage: Load<Vec<UnitUsage>>,
    pub(crate) sort: SortKey,
    pub(crate) scroll: Scroll,
}

impl Default for TasksPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl TasksPanel {
    pub fn new() -> Self {
        Self {
            usage: Load::Idle,
            sort: SortKey::default(),
            scroll: Scroll::default(),
        }
    }

    /// Picks the next sort key and reorders what is already listed.
    fn cycle_sort(&mut self) {
        self.sort = self.sort.next();
        if let Load::Ready(units) = &mut self.usage {
            sort::sort(units, self.sort);
        }
        self.scroll.reset();
    }
}

impl PanelView for TasksPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0e4}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    /// Sampling starts when the panel is first shown, not at startup.
    fn on_open(&mut self) -> Vec<Job> {
        if self.usage != Load::Idle {
            return vec![];
        }
        self.usage = Load::Loading;
        vec![job::usage_job()]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        match code {
            KeyCode::Char('s') => self.cycle_sort(),
            other => {
                self.scroll.handle_key(other);
            }
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Usage(Ok(mut units)) => {
                sort::sort(&mut units, self.sort);
                self.usage = Load::Ready(units);
            }
            Message::Usage(Err(reason)) => self.usage = Load::Failed(reason),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
