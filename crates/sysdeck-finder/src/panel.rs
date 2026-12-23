//! The panel of the Finder for the shell: its keys and its place in the sidebar.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{borrow::Cow, path::PathBuf};

use crossterm::event::KeyEvent;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_finder_index::{Plan, plan};
use sysdeck_panel::{Focus, Job, Message, PanelView, Shortcut, ShortcutGroup};

use crate::ID;
use crate::job::{Scanner, Systemd, job};
use crate::keys::action_of;
use crate::state::Finder;

pub struct FinderPanel {
    finder: Finder,
    place: Option<Plan>,
    scanner: Arc<dyn Scanner>,
    /// What the clock says now, in seconds since 1970; the tests give their own.
    clock: fn() -> u64,
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl FinderPanel {
    /// The panel as it runs: the home and the state of the user, and the user manager of systemd.
    pub fn new() -> Self {
        let place = plan(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME")).ok();
        Self::with(place, Arc::new(Systemd), now_seconds)
    }

    pub fn with(place: Option<Plan>, scanner: Arc<dyn Scanner>, clock: fn() -> u64) -> Self {
        Self {
            finder: Finder::new(),
            place,
            scanner,
            clock,
        }
    }
}

impl PanelView for FinderPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f002}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_title"),
            vec![
                Shortcut::new("Up/Down", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Enter", t!("key_reveal")),
                Shortcut::new("Ctrl-Y", t!("key_copy")),
                Shortcut::new("Ctrl-R", t!("key_scan")),
                Shortcut::new("Ctrl-U", t!("key_clear")),
                Shortcut::new("Esc", t!("key_escape")),
            ],
        )]
    }

    /// The index is read, and the job that holds it starts, the first time the panel is shown.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(requests) = self.finder.waiting.take() else {
            return vec![];
        };
        vec![job(requests, self.place.clone(), Arc::clone(&self.scanner))]
    }

    /// The line is text: every key is for it, even `q` and `Esc`.
    fn captures_text(&self) -> bool {
        true
    }

    fn handle_key_event(&mut self, key: KeyEvent, focus: Focus) -> Vec<Job> {
        if focus == Focus::Work
            && let Some(action) = action_of(key)
        {
            self.finder.act(action);
        }
        vec![]
    }

    fn take_focus_release(&mut self) -> bool {
        self.finder.take_release()
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.finder.take_copy()
    }

    fn take_reveal(&mut self) -> Option<PathBuf> {
        self.finder.take_reveal()
    }

    fn apply(&mut self, message: Message) {
        self.finder.apply(message);
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        crate::draw::draw(frame, area, &mut self.finder, (self.clock)());
    }
}

#[cfg(test)]
mod tests;
