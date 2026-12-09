//! The mouse and the clipboard, which only the panel on screen may ask for.

use crossterm::event::{KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use sysdeck_panel::{Focus, Job, PanelView};

use super::App;
use crate::{clock, hits::Hits};

impl App {
    /// Whether the mouse should be captured now: only while the work area has the focus
    /// and the selected panel wants it, and never under the password prompt or the help
    /// modal. Anywhere else the terminal keeps its own selection.
    pub fn wants_mouse(&self) -> bool {
        self.panel_in_use().is_some_and(|p| p.wants_mouse())
    }

    /// Whether pasted text should arrive whole now, under the same conditions.
    pub fn wants_paste(&self) -> bool {
        self.panel_in_use().is_some_and(|p| p.takes_paste())
    }

    /// Text pasted on the host terminal, for the panel that asked to take it whole.
    pub fn paste(&mut self, text: &str) {
        if self.wants_paste()
            && let Some(panel) = self.selected_panel_mut()
        {
            panel.paste(text);
        }
    }

    /// The selected panel, while the work area has the focus and nothing is over it.
    fn panel_in_use(&self) -> Option<&dyn PanelView> {
        (self.focus == Focus::Work && !self.covered() && !self.calendar.is_open())
            .then(|| self.panels.get(self.selected))
            .flatten()
            .map(AsRef::as_ref)
    }

    /// What the selected panel asked to copy, if anything, for the host terminal's
    /// clipboard. Only the panel on screen is asked.
    pub fn take_clipboard(&mut self) -> Option<String> {
        if let Some(text) = self.nix.take_copy() {
            return Some(text);
        }
        self.selected_panel_mut()?.take_clipboard()
    }

    /// Whether the mouse should be captured at all. In the dashboard the shell itself takes
    /// clicks (the module list and the keys in the help line), so it is captured whatever the
    /// panel; held back only while something is over the screen. When only a panel is shown
    /// (the terminal, the launcher) it is the panel's to ask for.
    pub fn captures_mouse(&self) -> bool {
        if self.is_bare() {
            return self.wants_mouse() || !self.hits.regions.is_empty();
        }
        !self.covered() && !self.panels.is_empty()
    }

    fn covered(&self) -> bool {
        self.prompt.is_active() || self.help.is_open() || self.nix.is_open()
    }

    /// A mouse event. A left click on a module chooses it, and one on a key of the help line
    /// presses it; a click in the work area gives it the focus. What is left goes to the
    /// selected panel when the mouse is captured for it.
    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if self.covered() {
            return vec![];
        }
        let left_click = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left));
        if self.calendar.is_open() {
            if left_click {
                self.calendar_click(mouse.column, mouse.row);
            }
            return vec![];
        }
        if left_click && let Some(jobs) = self.click(mouse.column, mouse.row) {
            return jobs;
        }
        if !self.wants_mouse() {
            return vec![];
        }
        self.selected_panel_mut()
            .map(|panel| panel.handle_mouse(mouse))
            .unwrap_or_default()
    }

    /// What a click does when it is the shell's: the work it starts, or `None` if the click is
    /// not on anything of the shell's.
    fn click(&mut self, column: u16, row: u16) -> Option<Vec<Job>> {
        if self.hits.on_clock(column, row) {
            self.calendar.open(clock::today());
            return Some(vec![]);
        }
        if let Some(keys) = self.hits.keys_at(column, row).map(<[_]>::to_vec) {
            let mut jobs = Vec::new();
            for code in keys {
                jobs.extend(self.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE)));
            }
            return Some(jobs);
        }
        if self.is_bare() {
            return None;
        }
        if let Some(module) = self
            .hits
            .module_at(column, row)
            .filter(|m| *m < self.panels.len())
        {
            self.selected = module;
            self.focus = Focus::Work;
            return Some(self.open_selected());
        }
        if self.hits.in_work(column, row) && self.focus == Focus::Sidebar {
            self.focus = Focus::Work;
        }
        None
    }

    /// A click while the calendar is open: on it, it presses its arrows and keys; anywhere else,
    /// including the clock that opened it, it closes it.
    fn calendar_click(&mut self, column: u16, row: u16) {
        if !self.hits.in_calendar(column, row) {
            self.calendar.close();
            return;
        }
        if let Some(keys) = self.hits.keys_at(column, row).map(<[_]>::to_vec) {
            for code in keys {
                self.calendar.handle_key(code);
            }
        }
    }

    pub(crate) fn hits_mut(&mut self) -> &mut Hits {
        &mut self.hits
    }
}
