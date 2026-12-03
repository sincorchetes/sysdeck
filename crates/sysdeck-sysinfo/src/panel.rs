//! The Sysinfo panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PAGE, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Message, Request},
    kernel_view::KernelState,
    model::Info,
};

/// What the lower part of the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The weaknesses of the CPU.
    Cpu,
    /// The releases of Linux that kernel.org lists.
    Releases,
}

pub struct SysinfoPanel {
    pub(crate) status: Load<Info, String>,
    /// The vulnerability the cursor is on.
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
    requests: mpsc::Sender<Request>,
    /// The other end of `requests`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Request>>,
    /// What kernel.org said about the releases of Linux, if the user asked.
    pub(crate) kernel: KernelState,
    pub(crate) view: View,
}

impl Default for SysinfoPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl SysinfoPanel {
    pub fn new() -> Self {
        let (requests, waiting) = mpsc::channel(2);
        Self {
            status: Load::Idle,
            selected: 0,
            scroll: Scroll::default(),
            requests,
            waiting: Some(waiting),
            kernel: KernelState::NotChecked,
            view: View::Cpu,
        }
    }

    pub(crate) fn info(&self) -> Option<&Info> {
        match &self.status {
            Load::Ready(info) => Some(info),
            _ => None,
        }
    }

    /// `c`: asks kernel.org, once, unless it is being asked already. This is the only way the
    /// network is ever touched.
    fn ask_kernel_org(&mut self) {
        if self.kernel == KernelState::Checking {
            return;
        }
        if self.requests.try_send(Request::Kernel).is_ok() {
            self.kernel = KernelState::Checking;
        }
    }

    fn step(&mut self, delta: isize) {
        let last = self
            .info()
            .map_or(0, |i| i.vulnerabilities.len().saturating_sub(1));
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }
}

impl PanelView for SysinfoPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f05a}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_sysinfo"),
            vec![
                Shortcut::new("j/k PgUp/PgDn", t!("key_select")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("r", t!("key_refresh")),
                Shortcut::new("c", t!("key_kernel")),
                Shortcut::new("t", t!("key_view")),
            ],
        )]
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(requests) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(requests)]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::PageUp => self.step(-isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.step(isize::MAX / 2),
            // A full queue means a reading is already asked for.
            KeyCode::Char('r') => {
                let _ = self.requests.try_send(Request::Read);
            }
            KeyCode::Char('c') => self.ask_kernel_org(),
            KeyCode::Char('t') => {
                self.view = match self.view {
                    View::Cpu => View::Releases,
                    View::Releases => View::Cpu,
                };
            }
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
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
            Message::Info(info) => {
                self.selected = self
                    .selected
                    .min(info.vulnerabilities.len().saturating_sub(1));
                self.status = Load::Ready(info);
            }
            Message::Kernel(Ok(releases)) => self.kernel = KernelState::Got(releases),
            Message::Kernel(Err(reason)) => self.kernel = KernelState::Failed(reason),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
