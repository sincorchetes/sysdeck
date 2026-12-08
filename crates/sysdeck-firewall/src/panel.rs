//! The Firewall panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::{
    firewall::{Backend, FirewallStatus},
    netfilter::Rule,
};
use sysdeck_panel::{Focus, Job, PanelView, Scroll};

use crate::{
    ID, Load, RulesFailure, draw,
    rules_view::{self, Tab},
    tasks,
    zones::{self, ZonesView},
};

/// What the background jobs tell the panel.
#[derive(Debug)]
pub enum Message {
    Status(Result<FirewallStatus, String>),
    Rules(Result<Vec<Rule>, RulesFailure>),
    Zones(zones::Answer),
}

pub struct FirewallPanel {
    pub(crate) status: Load<FirewallStatus>,
    pub(crate) rules: Load<Vec<Rule>, RulesFailure>,
    /// The tab the user picked. Kept by name, not position, so it survives a reload of
    /// the rules (see [`FirewallPanel::active_tab`]).
    tab: Tab,
    pub(crate) scroll: Scroll,
    /// firewalld's zones, while they are being managed.
    pub(crate) zones: Option<ZonesView>,
}

impl Default for FirewallPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl FirewallPanel {
    pub fn new() -> Self {
        Self {
            // The service status is loaded at startup; the rules only when asked for.
            status: Load::Loading,
            rules: Load::Idle,
            tab: Tab::Status,
            scroll: Scroll::default(),
            zones: None,
        }
    }

    /// The tabs: Status, plus All and one per interface once the rules are loaded.
    pub fn tabs(&self) -> Vec<Tab> {
        match &self.rules {
            Load::Ready(rules) => rules_view::tabs(rules),
            _ => vec![Tab::Status],
        }
    }

    /// The tab being shown. While the rules reload their tabs vanish for a moment, and
    /// Status is shown meanwhile; the choice comes back with the rules.
    pub fn active_tab(&self) -> Tab {
        if self.tabs().contains(&self.tab) {
            self.tab.clone()
        } else {
            Tab::Status
        }
    }

    /// Moves to the next (`1`) or previous (`-1`) tab, wrapping around.
    fn step_tab(&mut self, delta: isize) {
        let tabs = self.tabs();
        let current = self.active_tab();
        let at = tabs.iter().position(|t| *t == current).unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(tabs.len() as isize) as usize;
        self.set_tab(tabs[next].clone());
    }

    /// Jumps to the n-th tab (counting from 0), if there is one.
    fn jump_tab(&mut self, index: usize) {
        if let Some(tab) = self.tabs().get(index).cloned() {
            self.set_tab(tab);
        }
    }

    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.scroll.reset();
    }

    /// Asks for a (re)load of the rules, unless one is already running. Only a read the
    /// user asked for with a key may be `interactive`, that is, let polkit ask for a
    /// password.
    fn request_rules(&mut self, interactive: bool) -> Vec<Job> {
        if self.rules == Load::Loading {
            return vec![];
        }
        self.rules = Load::Loading;
        vec![tasks::rules_job(interactive)]
    }

    /// Zones are firewalld's: they open only while it is the firewall in use.
    fn open_zones(&mut self) -> Vec<Job> {
        let firewalld = matches!(&self.status,
            Load::Ready(s) if s.active_backend() == Some(Backend::Firewalld));
        if !firewalld {
            return vec![];
        }
        let declarative = std::path::Path::new("/etc/NIXOS").exists();
        self.zones = Some(ZonesView::new(declarative));
        vec![zones::job::job(zones::Request::Zones)]
    }

    fn zones_key(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(view) = &mut self.zones else {
            return vec![];
        };
        match view.handle_key(code) {
            zones::Step::Stay => vec![],
            zones::Step::Ask(request) => vec![zones::job::job(request)],
            zones::Step::Close => {
                self.zones = None;
                vec![]
            }
        }
    }
}

impl PanelView for FirewallPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f132}"
    }

    fn help(&self) -> Cow<'static, str> {
        if self.zones.is_some() {
            return t!("zones.help");
        }
        t!("help")
    }

    fn captures_text(&self) -> bool {
        self.zones.is_some()
    }

    fn on_start(&mut self) -> Vec<Job> {
        vec![tasks::status_job()]
    }

    /// The rules are read when the panel is first shown, not at startup, so `sysdeckd`
    /// is only started (by D-Bus activation) when someone looks at them.
    fn on_open(&mut self) -> Vec<Job> {
        if self.rules == Load::Idle {
            return self.request_rules(false);
        }
        vec![]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus == Focus::Work && self.zones.is_some() {
            return self.zones_key(code);
        }
        if code == KeyCode::Char('r') {
            return self.request_rules(false);
        }
        if focus != Focus::Work {
            return vec![];
        }
        match code {
            KeyCode::Char('a') => return self.request_rules(true),
            KeyCode::Char('z') => return self.open_zones(),
            KeyCode::Tab => self.step_tab(1),
            KeyCode::BackTab => self.step_tab(-1),
            KeyCode::Char(digit @ '1'..='9') => self.jump_tab(usize::from(digit as u8 - b'1')),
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
            Message::Status(Ok(status)) => self.status = Load::Ready(status),
            Message::Status(Err(e)) => self.status = Load::Failed(e),
            Message::Rules(Ok(rules)) => self.rules = Load::Ready(rules),
            Message::Rules(Err(failure)) => self.rules = Load::Failed(failure),
            Message::Zones(answer) => {
                if let Some(view) = &mut self.zones {
                    view.apply(answer);
                }
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
