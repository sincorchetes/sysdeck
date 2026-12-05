//! What the tests of the job, the panel and the drawing share: entries, a journal that is said and
//! not read, and the keys.

use std::sync::Mutex;

use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use crate::{
    journal::{Lines, Source},
    model::{Entry, Filter, Page, Position, Priority, Trouble},
    panel::LogsPanel,
};

/// A moment in 2026, to which the entries are numbered.
pub const T0: u64 = 1_780_000_000_000_000;

pub fn entry(n: u64, priority: u8, source: &str, message: &str) -> Entry {
    let time = T0 + n * 1_000_000;
    Entry {
        position: Position {
            time,
            cursor: format!("cursor-{n}"),
        },
        time,
        priority: Priority(priority),
        source: source.into(),
        pid: Some(100 + u32::try_from(n).unwrap()),
        message: message.into(),
        boot: "22222222222222222222222222222222".into(),
        fields: vec![
            ("MESSAGE".into(), message.into()),
            ("PRIORITY".into(), priority.to_string()),
            ("_SYSTEMD_UNIT".into(), source.into()),
        ],
    }
}

/// `count` entries, `first`, `first + 1`... with a message each.
pub fn run(first: u64, count: u64) -> Vec<Entry> {
    (first..first + count)
        .map(|n| entry(n, 6, "a.service", &format!("message {n}")))
        .collect()
}

pub fn page(entries: Vec<Entry>, exhausted: bool) -> Page {
    Page {
        entries,
        exhausted,
        searched_to: None,
    }
}

/// A journal that answers what it is told to, and writes down what it is asked.
pub struct Fake {
    pub newest: Mutex<Result<Page, Trouble>>,
    pub older: Mutex<Result<Page, Trouble>>,
    pub tail: Mutex<Vec<Entry>>,
    pub units: Mutex<Vec<String>>,
    pub calls: Mutex<Vec<String>>,
}

impl Fake {
    pub fn new(newest: Result<Page, Trouble>) -> Self {
        Self {
            newest: Mutex::new(newest),
            older: Mutex::new(Ok(page(vec![], true))),
            tail: Mutex::new(vec![]),
            units: Mutex::new(vec![]),
            calls: Mutex::new(vec![]),
        }
    }

    fn note(&self, what: String) {
        self.calls.lock().unwrap().push(what);
    }
}

impl Source for Fake {
    fn newest(&self, filter: &Filter, _: u64) -> Result<Page, Trouble> {
        self.note(format!("newest {:?}", filter.level));
        self.newest.lock().unwrap().clone()
    }

    fn older(&self, _: &Filter, before: &Position, _: u64) -> Result<Page, Trouble> {
        self.note(format!("older {}", before.cursor));
        self.older.lock().unwrap().clone()
    }

    fn lines(&self, _: &Filter, _: u64) -> Result<Lines, Trouble> {
        self.note("lines".into());
        Ok(Lines {
            lines: vec!["one line".into()],
            cut: false,
        })
    }

    fn units(&self, _: &Filter, _: u64) -> Result<Vec<String>, Trouble> {
        self.note("units".into());
        Ok(self.units.lock().unwrap().clone())
    }

    fn after(&self, _: &Filter, after: &Position) -> Result<Vec<Entry>, Trouble> {
        self.note(format!("after {}", after.cursor));
        Ok(std::mem::take(&mut *self.tail.lock().unwrap()))
    }
}

pub fn press(panel: &mut LogsPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub fn type_text(panel: &mut LogsPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

pub fn sent(panel: &mut LogsPanel) -> Vec<crate::job::Request> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

/// A panel that has asked for its first page and been given `entries`, as the job would.
pub fn loaded(entries: Vec<Entry>, exhausted: bool) -> LogsPanel {
    let mut panel = LogsPanel::new();
    panel.reload();
    let _ = sent(&mut panel);
    panel.apply(Box::new(crate::job::Message::Page {
        generation: panel.generation,
        page: page(entries, exhausted),
        older: false,
    }));
    panel
}
