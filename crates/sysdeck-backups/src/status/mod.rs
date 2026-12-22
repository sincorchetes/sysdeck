//! The second tab of the panel: how the copies stand (`docs/design/backups.md`, "The panel, the
//! status"). It reads `Status` of the service, which says for each volume how its last attempt ended,
//! whether it is late and when a copy is due, and shows it as it is read: the same `due` and `late`
//! that the calendar decides by, with no other clock in the panel. It is **read when it is opened and
//! when the person asks** (`F5`), never by itself: `read` asks polkit, and a reading every few seconds
//! would ask the person for the password again each time it expires.

use std::{
    borrow::Cow,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, Message, PAGE, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{client::BackupsClient, jobs::limited, model::Failure};
use report::{Report, parse};
pub use run::Outcome;
use run::Ran;

mod draw;
pub mod report;
mod run;

/// Id that routes messages to this tab.
pub const ID: &str = "backups-status";

/// What the task tells the panel: when it was read, in seconds of the wall clock, and what the service
/// said.
struct Read {
    at: u64,
    lines: Result<Vec<String>, Failure>,
}

pub struct StatusPanel {
    client: Arc<dyn BackupsClient>,
    pub(crate) report: Load<Report, Failure>,
    pub(crate) cursor: usize,
    pub(crate) scroll: Scroll,
    /// When what is on screen was read.
    pub(crate) read_at: Option<u64>,
    /// The source that a copy is being asked for, until the person answers.
    pub(crate) ask: Option<String>,
    /// What came of the last copy that was asked for.
    pub(crate) outcome: Option<Outcome>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl StatusPanel {
    pub fn new(client: Arc<dyn BackupsClient>) -> Self {
        Self {
            client,
            report: Load::Idle,
            cursor: 0,
            scroll: Scroll::default(),
            read_at: None,
            ask: None,
            outcome: None,
        }
    }

    fn rows(&self) -> usize {
        match &self.report {
            Load::Ready(report) => report.rows.len(),
            _ => 0,
        }
    }

    /// The name of the source the cursor is on, as the status says it.
    fn name_at_cursor(&self) -> Option<String> {
        match &self.report {
            Load::Ready(report) => report.rows.get(self.cursor).map(|row| row.name.clone()),
            _ => None,
        }
    }

    fn reading(&mut self) -> Vec<Job> {
        self.report = Load::Loading;
        let client = Arc::clone(&self.client);
        vec![Job::new(ID, move |out| async move {
            let at = now();
            let lines = limited(client.report()).await;
            out.send(Read { at, lines }).await;
        })]
    }

    fn step(&mut self, by: isize) {
        let last = self.rows().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }
}

impl PanelView for StatusPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("tab_status")
    }

    fn icon(&self) -> &'static str {
        "\u{f187}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("status_help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_status"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("b", t!("key_status_run")),
                Shortcut::new("F5", t!("key_status_reload")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.reading()
    }

    /// While the question waits, every key is the answer: `q` and `Esc` too.
    fn captures_text(&self) -> bool {
        self.ask.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.ask.is_some() {
            return self.answer_run(code == KeyCode::Char('y'));
        }
        self.outcome = None;
        match code {
            KeyCode::Char('b') => self.ask_run(),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE as isize),
            KeyCode::PageUp => self.step(-(PAGE as isize)),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.rows().saturating_sub(1),
            KeyCode::F(5) | KeyCode::Char('R') => return self.reading(),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: Message) {
        let message = match message.downcast::<Ran>() {
            Ok(ran) => return self.ran(*ran),
            Err(message) => message,
        };
        let Ok(read) = message.downcast::<Read>() else {
            return;
        };
        self.read_at = Some(read.at);
        self.report = match read.lines {
            Ok(lines) => Load::Ready(parse(&lines)),
            Err(failure) => Load::Failed(failure),
        };
        self.step(0);
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_maintenance;
#[cfg(test)]
mod tests_run;
#[cfg(test)]
mod tests_screen;
