//! A panel made of other panels, one on show at a time, with a bar of tabs on top.
//!
//! The shell sees one entry of the module list. Each tab is an ordinary [`PanelView`] with its
//! own id, state and jobs; `Tabbed` hands it the keys, the mouse and the messages addressed to
//! it, and draws only the bar. `[` and `]` change tab, unless the tab is taking typed text.

#[cfg(test)]
mod tests;

use std::{borrow::Cow, ops::Range};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;

use crate::{
    job::{Job, Message},
    palette,
    panel::{Focus, PanelView},
    shortcuts::{Shortcut, ShortcutGroup},
};

pub struct Tabbed {
    id: &'static str,
    title: fn() -> Cow<'static, str>,
    icon: &'static str,
    tabs: Vec<Box<dyn PanelView>>,
    opened: Vec<bool>,
    current: usize,
    /// Where the bar was drawn last and the columns each label took, to find the tab
    /// under a click.
    bar: Rect,
    labels: Vec<Range<u16>>,
}

impl Tabbed {
    pub fn new(
        id: &'static str,
        title: fn() -> Cow<'static, str>,
        icon: &'static str,
        tabs: Vec<Box<dyn PanelView>>,
    ) -> Self {
        let opened = vec![false; tabs.len()];
        Self {
            id,
            title,
            icon,
            tabs,
            opened,
            current: 0,
            bar: Rect::default(),
            labels: Vec::new(),
        }
    }

    /// The tab on show, if there is any.
    fn shown(&mut self) -> Option<&mut Box<dyn PanelView>> {
        self.tabs.get_mut(self.current)
    }

    fn shown_ref(&self) -> Option<&dyn PanelView> {
        self.tabs.get(self.current).map(|tab| tab.as_ref())
    }

    /// Opens the tab on show the first time it is on show.
    fn open_shown(&mut self) -> Vec<Job> {
        match self.opened.get_mut(self.current) {
            Some(opened) if !*opened => {
                *opened = true;
                self.tabs[self.current].on_open()
            }
            _ => vec![],
        }
    }

    /// Moves `by` tabs (wrapping) and opens the one reached.
    fn switch(&mut self, forward: bool) -> Vec<Job> {
        let count = self.tabs.len();
        if count < 2 {
            return vec![];
        }
        self.current = if forward {
            (self.current + 1) % count
        } else {
            (self.current + count - 1) % count
        };
        self.open_shown()
    }

    /// `[` or `]`, when the tab on show does not want the key for itself.
    fn tab_key(&self, key: KeyEvent, focus: Focus) -> Option<bool> {
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let free = focus == Focus::Work && plain && !self.captures_text();
        match key.code {
            KeyCode::Char(']') if free => Some(true),
            KeyCode::Char('[') if free => Some(false),
            _ => None,
        }
    }

    fn draw_bar(&mut self, frame: &mut Frame, area: Rect) {
        let mut spans = vec![Span::raw(" ")];
        let mut column = area.x + 1;
        self.labels.clear();
        for (index, tab) in self.tabs.iter().enumerate() {
            let style = if index == self.current {
                Style::new()
                    .fg(palette::accent())
                    .bg(palette::surface())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(palette::muted())
            };
            let label = Span::styled(format!(" {} ", tab.title()), style);
            let width = u16::try_from(label.width()).unwrap_or(u16::MAX);
            self.labels.push(column..column.saturating_add(width));
            column = column.saturating_add(width);
            spans.push(label);
        }
        self.bar = area;
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }

    /// The tab whose label is under a left click on the bar.
    fn tab_at(&self, mouse: MouseEvent) -> Option<usize> {
        let on_bar = mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && self.bar.height > 0
            && mouse.row == self.bar.y;
        if !on_bar {
            return None;
        }
        self.labels
            .iter()
            .position(|label| label.contains(&mouse.column))
    }
}

impl PanelView for Tabbed {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> Cow<'static, str> {
        (self.title)()
    }

    fn icon(&self) -> &'static str {
        self.icon
    }

    fn help(&self) -> Cow<'static, str> {
        self.shown_ref()
            .map_or_else(|| t!("help_work"), |tab| tab.help())
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        let mut groups = self
            .shown_ref()
            .map(|tab| tab.shortcuts())
            .unwrap_or_default();
        groups.push(ShortcutGroup::new(
            t!("tabs_group"),
            vec![Shortcut::new("[ ]", t!("tabs_switch"))],
        ));
        groups
    }

    fn on_start(&mut self) -> Vec<Job> {
        self.tabs
            .iter_mut()
            .flat_map(|tab| tab.on_start())
            .collect()
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.open_shown()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        self.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE), focus)
    }

    fn handle_key_event(&mut self, key: KeyEvent, focus: Focus) -> Vec<Job> {
        if let Some(forward) = self.tab_key(key, focus) {
            return self.switch(forward);
        }
        self.shown()
            .map(|tab| tab.handle_key_event(key, focus))
            .unwrap_or_default()
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let [bar, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        self.draw_bar(frame, bar);
        if let Some(tab) = self.shown() {
            tab.draw(frame, body);
        }
    }

    fn captures_text(&self) -> bool {
        self.shown_ref().is_some_and(|tab| tab.captures_text())
    }

    fn take_focus_release(&mut self) -> bool {
        self.tabs.iter_mut().any(|tab| tab.take_focus_release())
    }

    fn take_sidebar_toggle(&mut self) -> bool {
        self.tabs.iter_mut().any(|tab| tab.take_sidebar_toggle())
    }

    fn takes_paste(&self) -> bool {
        self.shown_ref().is_some_and(|tab| tab.takes_paste())
    }

    fn paste(&mut self, text: &str) {
        if let Some(tab) = self.shown() {
            tab.paste(text);
        }
    }

    /// Always: the bar of tabs is clicked whatever the tab on show does with the mouse.
    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if let Some(index) = self.tab_at(mouse) {
            self.current = index;
            return self.open_shown();
        }
        self.shown()
            .filter(|tab| tab.wants_mouse())
            .map(|tab| tab.handle_mouse(mouse))
            .unwrap_or_default()
    }

    fn nixos(&self) -> Option<String> {
        self.shown_ref()?.nixos()
    }

    fn nixos_note(&self) -> Option<Cow<'static, str>> {
        self.shown_ref()?.nixos_note()
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.tabs.iter_mut().find_map(|tab| tab.take_clipboard())
    }

    fn take_launched(&mut self) -> bool {
        self.tabs.iter_mut().any(|tab| tab.take_launched())
    }

    fn take_command(&mut self) -> Option<String> {
        self.tabs.iter_mut().find_map(|tab| tab.take_command())
    }

    fn take_package_file(&mut self) -> Option<String> {
        self.tabs.iter_mut().find_map(|tab| tab.take_package_file())
    }

    fn owns(&self, panel: &str) -> bool {
        self.id == panel || self.tabs.iter().any(|tab| tab.owns(panel))
    }

    fn apply_to(&mut self, panel: &str, message: Message) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.owns(panel)) {
            tab.apply_to(panel, message);
        }
    }
}
