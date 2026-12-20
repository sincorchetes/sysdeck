//! The keys and the messages of the panel; what is on screen is in `draw`, where the person is in
//! `state`.

use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Message, PAGE, PanelView, Scroll, Shortcut, ShortcutGroup};

use crate::{
    ID,
    client::BackupsClient,
    draw,
    jobs::{Reply, run},
    state::{Browser, Command},
};

pub struct BackupsPanel {
    client: Arc<dyn BackupsClient>,
    pub(crate) browser: Browser,
    pub(crate) scroll: Scroll,
    /// Up while a restore goes, for the task that marks its seconds.
    live: Arc<AtomicBool>,
    /// When the restore that goes began.
    pub(crate) since: Option<Instant>,
}

impl BackupsPanel {
    pub fn new(client: Arc<dyn BackupsClient>) -> Self {
        Self {
            client,
            browser: Browser::default(),
            scroll: Scroll::default(),
            live: Arc::new(AtomicBool::new(false)),
            since: None,
        }
    }

    /// What has to be asked becomes the tasks that ask it.
    fn jobs(&mut self, command: Option<Command>) -> Vec<Job> {
        let Some(command) = command else {
            return vec![];
        };
        if matches!(command, Command::Restore(_)) {
            self.since = Some(Instant::now());
            self.live.store(true, Ordering::SeqCst);
        }
        vec![run(
            Arc::clone(&self.client),
            command,
            Arc::clone(&self.live),
        )]
    }

    fn answer(&mut self, code: KeyCode) -> Vec<Job> {
        let command = self.browser.answer(code == KeyCode::Char('y'));
        self.jobs(command)
    }

    fn navigate(&mut self, code: KeyCode) -> Vec<Job> {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.browser.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.browser.step(-1),
            KeyCode::PageDown => self.browser.step(PAGE as isize),
            KeyCode::PageUp => self.browser.step(-(PAGE as isize)),
            KeyCode::Home => self.browser.move_to(0),
            KeyCode::End => self.browser.move_to(usize::MAX),
            KeyCode::Backspace => self.browser.up(),
            KeyCode::Char('r') => self.browser.ask_restore(),
            KeyCode::Char('x') => {
                let command = self.browser.ask_stop();
                return self.jobs(command);
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                let command = self.browser.enter();
                return self.jobs(command);
            }
            KeyCode::F(5) | KeyCode::Char('R') => {
                let command = self.browser.reload();
                return self.jobs(Some(command));
            }
            _ => {}
        }
        vec![]
    }
}

impl PanelView for BackupsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("tab_restore")
    }

    fn icon(&self) -> &'static str {
        "\u{f187}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_backups"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Enter", t!("key_open")),
                Shortcut::new("Backspace", t!("key_up")),
                Shortcut::new("r", t!("key_restore")),
                Shortcut::new("x", t!("key_stop")),
                Shortcut::new("F5", t!("key_reload")),
            ],
        )]
    }

    /// The snapshots are read the first time the panel is shown, and then when the person asks.
    fn on_open(&mut self) -> Vec<Job> {
        let command = self.browser.load_snapshots();
        self.jobs(Some(command))
    }

    /// While the question waits, every key is the answer: `q` and `Esc` too.
    fn captures_text(&self) -> bool {
        self.browser.confirm.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.browser.confirm.is_some() {
            return self.answer(code);
        }
        self.browser.outcome = None;
        self.navigate(code)
    }

    fn apply(&mut self, message: Message) {
        let Ok(reply) = message.downcast::<Reply>() else {
            return;
        };
        match *reply {
            Reply::Snapshots(read) => self.browser.took_snapshots(read),
            Reply::Tree {
                snapshot,
                path,
                read,
            } => self.browser.took_tree(&snapshot, &path, read),
            Reply::Started { pin, read } => self.browser.started(&pin, read),
            Reply::Polled { job, read } => self.browser.polled(&job, read),
            Reply::Stopped { job, read } => self.browser.stopped(&job, read),
        }
        if self.browser.running.is_none() {
            self.live.store(false, Ordering::SeqCst);
            self.since = None;
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_failures;
#[cfg(test)]
mod tests_keys;
