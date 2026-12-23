//! A scripted panel for the shell's tests: it records what the shell does to it.

use std::{
    borrow::Cow,
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::{Frame, layout::Rect, widgets::Paragraph};
use sysdeck_panel::{Attach, Focus, Job, Message, PanelView, Shortcut, ShortcutGroup};

#[derive(Debug, Default)]
pub struct Log {
    pub started: usize,
    pub opened: usize,
    pub keys: Vec<(KeyCode, Focus)>,
    /// Whole key events, modifiers included, as `handle_key_event` got them.
    pub events: Vec<KeyEvent>,
    pub messages: Vec<u32>,
    pub draws: usize,
    /// What the panel answers to `captures_text`.
    pub capturing: bool,
    /// What the panel answers, once, to `take_focus_release`.
    pub release: bool,
    /// What the panel answers, once, to `take_launched`.
    pub launched: bool,
    /// What the panel answers to `wants_mouse`.
    pub mouse_wanted: bool,
    /// The mouse events the panel got.
    pub mice: Vec<MouseEvent>,
    /// What the panel hands over, once, to `take_command`.
    pub command: Option<String>,
    /// Whether the panel is a terminal, and what was written in it.
    pub terminal: bool,
    pub typed: Vec<String>,
    /// A package file handed over once, whether this panel installs them, and those it got.
    pub package: Option<String>,
    pub installer: bool,
    pub opened_files: Vec<String>,
    /// A unit handed over once, whether this panel shows the journal, and the units it showed.
    pub log_unit: Option<String>,
    pub journal: bool,
    pub shown_logs: Vec<String>,
    /// A path handed over once to be shown in its folder, whether this panel shows files, and
    /// the paths it showed.
    pub reveal: Option<PathBuf>,
    pub files: bool,
    pub revealed: Vec<PathBuf>,
    /// A stream handed over once (the console of a machine), whether this panel is a terminal
    /// that shows them, and the titles of those it showed.
    pub stream: Option<Attach>,
    pub streams: Vec<String>,
    /// What the panel hands over, once, to `take_clipboard`.
    pub clipboard: Option<String>,
    /// What the panel answers, once, to `take_sidebar_toggle`.
    pub sidebar_toggle: bool,
    /// What the panel answers to `takes_paste`, and what was pasted into it.
    pub takes_paste: bool,
    pub pasted: Vec<String>,
    /// Whether the panel was told to draw itself as a launcher.
    pub compact: bool,
    /// What the panel answers to `nixos`.
    pub nixos: Option<String>,
    /// What the panel answers to `nixos_note`.
    pub nixos_note: Option<String>,
}

pub type SharedLog = Rc<RefCell<Log>>;

pub struct Fake {
    id: &'static str,
    log: SharedLog,
}

/// A fake panel and the log the test reads it back from.
pub fn fake(id: &'static str) -> (Box<dyn PanelView>, SharedLog) {
    let log = SharedLog::default();
    let panel = Fake {
        id,
        log: Rc::clone(&log),
    };
    (Box::new(panel), log)
}

fn one_job(id: &'static str) -> Vec<Job> {
    vec![Job::new(id, |_| async {})]
}

impl PanelView for Fake {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> Cow<'static, str> {
        Cow::Borrowed(self.id)
    }

    fn icon(&self) -> &'static str {
        "*"
    }

    fn help(&self) -> Cow<'static, str> {
        Cow::Borrowed("fake help")
    }

    /// One group, titled with the panel's id, so a test can tell whose keys are listed.
    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            format!("keys of {}", self.id),
            vec![Shortcut::new("x", format!("does x in {}", self.id))],
        )]
    }

    fn on_start(&mut self) -> Vec<Job> {
        self.log.borrow_mut().started += 1;
        one_job(self.id)
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.log.borrow_mut().opened += 1;
        one_job(self.id)
    }

    fn captures_text(&self) -> bool {
        self.log.borrow().capturing
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        self.log.borrow_mut().keys.push((code, focus));
        one_job(self.id)
    }

    fn handle_key_event(&mut self, key: KeyEvent, _focus: Focus) -> Vec<Job> {
        self.log.borrow_mut().events.push(key);
        one_job(self.id)
    }

    fn show_compact(&mut self) {
        self.log.borrow_mut().compact = true;
    }

    fn take_launched(&mut self) -> bool {
        std::mem::take(&mut self.log.borrow_mut().launched)
    }

    fn take_focus_release(&mut self) -> bool {
        std::mem::take(&mut self.log.borrow_mut().release)
    }

    fn take_sidebar_toggle(&mut self) -> bool {
        std::mem::take(&mut self.log.borrow_mut().sidebar_toggle)
    }

    fn takes_paste(&self) -> bool {
        self.log.borrow().takes_paste
    }

    fn paste(&mut self, text: &str) {
        self.log.borrow_mut().pasted.push(text.to_owned());
    }

    fn wants_mouse(&self) -> bool {
        self.log.borrow().mouse_wanted
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.log.borrow_mut().clipboard.take()
    }

    fn take_package_file(&mut self) -> Option<String> {
        self.log.borrow_mut().package.take()
    }

    fn open_package_file(&mut self, path: &str) -> Option<Vec<Job>> {
        let mut log = self.log.borrow_mut();
        log.installer.then(|| {
            log.opened_files.push(path.to_owned());
            vec![]
        })
    }

    fn take_log_unit(&mut self) -> Option<String> {
        self.log.borrow_mut().log_unit.take()
    }

    fn open_unit_log(&mut self, unit: &str) -> Option<Vec<Job>> {
        let mut log = self.log.borrow_mut();
        log.journal.then(|| {
            log.shown_logs.push(unit.to_owned());
            vec![]
        })
    }

    fn take_reveal(&mut self) -> Option<PathBuf> {
        self.log.borrow_mut().reveal.take()
    }

    fn reveal(&mut self, path: &Path) -> Option<Vec<Job>> {
        let mut log = self.log.borrow_mut();
        log.files.then(|| {
            log.revealed.push(path.to_owned());
            vec![]
        })
    }

    fn take_stream(&mut self) -> Option<Attach> {
        self.log.borrow_mut().stream.take()
    }

    fn open_stream(&mut self, attach: Attach) -> Result<Vec<Job>, Attach> {
        let mut log = self.log.borrow_mut();
        if !log.terminal {
            return Err(attach);
        }
        log.streams.push(attach.title);
        Ok(vec![])
    }

    fn nixos(&self) -> Option<String> {
        self.log.borrow().nixos.clone()
    }

    fn nixos_note(&self) -> Option<Cow<'static, str>> {
        self.log.borrow().nixos_note.clone().map(Cow::Owned)
    }

    fn take_command(&mut self) -> Option<String> {
        self.log.borrow_mut().command.take()
    }

    fn type_command(&mut self, command: &str) -> Option<Vec<Job>> {
        let mut log = self.log.borrow_mut();
        log.terminal.then(|| {
            log.typed.push(command.to_owned());
            vec![]
        })
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        self.log.borrow_mut().mice.push(mouse);
        one_job(self.id)
    }

    fn apply(&mut self, message: Message) {
        if let Ok(number) = message.downcast::<u32>() {
            self.log.borrow_mut().messages.push(*number);
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.log.borrow_mut().draws += 1;
        frame.render_widget(Paragraph::new(format!("panel {}", self.id)), area);
    }
}
