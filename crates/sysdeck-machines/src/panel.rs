//! The state and the keys of the panel. Drawing is in [`crate::draw`].

use crate::{
    ID, draw,
    job::{LIST_EVERY, ask, poll},
    notice::{self, Notice},
    work::{Read, Reply, Request},
};
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use sysdeck_libvirt::Action;
use sysdeck_libvirt::{DomainInfo, DomainUuid, HvError, Hypervisor};
use sysdeck_panel::{Focus, Job, PanelView, Scroll, Shortcut, ShortcutGroup};

/// Rows a page key moves.
const PAGE: usize = 10;

pub use actions::Confirm;

/// The detail of the machine that was asked about, and which one it is.
pub struct Open {
    pub uuid: DomainUuid,
    /// `None` until the answer comes.
    pub read: Option<Result<Read, HvError>>,
}

pub struct MachinesPanel {
    pub(crate) hypervisor: Arc<dyn Hypervisor>,
    /// `None` until the first answer.
    pub(crate) machines: Option<Result<Vec<DomainInfo>, HvError>>,
    /// The machine that is chosen, by uuid: the list can change under the cursor.
    pub(crate) chosen: Option<DomainUuid>,
    pub(crate) open: Option<Open>,
    pub(crate) scroll: Scroll,
    /// A force off that waits for `y`.
    pub(crate) confirm: Option<Confirm>,
    pub(crate) notice: Option<Notice>,
    /// Down while another connection is the one on screen: the poll of this one ends.
    live: Arc<AtomicBool>,
}

impl MachinesPanel {
    pub fn new(hypervisor: Arc<dyn Hypervisor>) -> Self {
        Self {
            hypervisor,
            machines: None,
            chosen: None,
            open: None,
            scroll: Scroll::default(),
            confirm: None,
            notice: None,
            live: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Whether this connection is the one shown: it is read only while it is.
    pub(crate) fn set_live(&mut self, shown: bool) {
        self.live.store(shown, Ordering::SeqCst);
    }

    /// Whether this connection is the one that is read now.
    #[cfg(test)]
    pub(crate) fn is_live(&self) -> bool {
        self.live.load(Ordering::SeqCst)
    }

    pub(crate) fn list(&self) -> &[DomainInfo] {
        match &self.machines {
            Some(Ok(list)) => list,
            _ => &[],
        }
    }

    /// The row of the chosen machine, if it is still in the list.
    pub(crate) fn cursor(&self) -> Option<usize> {
        let chosen = self.chosen?;
        self.list().iter().position(|m| m.uuid() == chosen)
    }

    fn move_to(&mut self, row: usize) -> Vec<Job> {
        let Some(machine) = self.list().get(row) else {
            return vec![];
        };
        let uuid = machine.uuid();
        if self.chosen == Some(uuid) {
            return vec![];
        }
        self.chosen = Some(uuid);
        self.reopen()
    }

    fn step(&mut self, delta: isize) -> Vec<Job> {
        let last = self.list().len().saturating_sub(1);
        let row = self
            .cursor()
            .unwrap_or(0)
            .saturating_add_signed(delta)
            .min(last);
        self.move_to(row)
    }

    /// While the detail is open, it follows the cursor.
    fn reopen(&mut self) -> Vec<Job> {
        if self.open.is_none() {
            return vec![];
        }
        self.open_chosen()
    }

    fn open_chosen(&mut self) -> Vec<Job> {
        let Some(uuid) = self.chosen else {
            return vec![];
        };
        self.open = Some(Open { uuid, read: None });
        vec![ask(Arc::clone(&self.hypervisor), Request::Detail(uuid))]
    }

    fn toggle_detail(&mut self) -> Vec<Job> {
        if self.open.take().is_some() {
            return vec![];
        }
        self.open_chosen()
    }

    fn refresh(&self) -> Vec<Job> {
        let mut jobs = vec![ask(Arc::clone(&self.hypervisor), Request::List)];
        if let Some(open) = &self.open {
            jobs.push(ask(
                Arc::clone(&self.hypervisor),
                Request::Detail(open.uuid),
            ));
        }
        jobs
    }

    /// A new list: the cursor keeps its machine, or goes to the first if it is gone.
    fn take_list(&mut self, read: Result<Vec<DomainInfo>, HvError>) {
        self.machines = Some(read);
        if self.cursor().is_none() {
            self.chosen = self.list().first().map(DomainInfo::uuid);
            if self.open.is_some() {
                self.open = None;
            }
        }
    }

    fn take_detail(&mut self, uuid: DomainUuid, read: Result<Read, HvError>) {
        if let Some(open) = self.open.as_mut().filter(|open| open.uuid == uuid) {
            open.read = Some(read);
        }
    }
}

impl PanelView for MachinesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f2d2}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_machines"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Enter", t!("key_detail")),
                Shortcut::new("s", t!("key_start")),
                Shortcut::new("d", t!("key_shutdown")),
                Shortcut::new("f", t!("key_force_off")),
                Shortcut::new("b", t!("key_reboot")),
                Shortcut::new("p", t!("key_suspend")),
                Shortcut::new("u", t!("key_resume")),
                Shortcut::new("a", t!("key_autostart")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    fn on_open(&mut self) -> Vec<Job> {
        vec![poll(
            Arc::clone(&self.hypervisor),
            Request::List,
            LIST_EVERY,
            Arc::clone(&self.live),
        )]
    }

    /// While a force off waits for its answer, every key is the answer: `q` and `Esc` too.
    fn captures_text(&self) -> bool {
        self.confirm.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        self.notice = None;
        if self.confirm.is_some() {
            return self.answer_confirmation(code);
        }
        match code {
            KeyCode::Char('s') => self.on_action(Action::Start),
            KeyCode::Char('d') => self.on_action(Action::Shutdown),
            KeyCode::Char('f') => self.on_action(Action::ForceOff),
            KeyCode::Char('b') => self.on_action(Action::Reboot),
            KeyCode::Char('p') => self.on_action(Action::Suspend),
            KeyCode::Char('u') => self.on_action(Action::Resume),
            KeyCode::Char('a') => self.toggle_autostart(),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE as isize),
            KeyCode::PageUp => self.step(-(PAGE as isize)),
            KeyCode::Home => self.move_to(0),
            KeyCode::End => self.move_to(self.list().len().saturating_sub(1)),
            KeyCode::Enter => self.toggle_detail(),
            KeyCode::Char('r') => self.refresh(),
            _ => vec![],
        }
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(reply) = message.downcast::<Reply>() else {
            return;
        };
        match *reply {
            Reply::List(read) => self.take_list(read),
            Reply::Detail(uuid, read) => self.take_detail(uuid, read),
            Reply::Acted(action, outcome, list) => {
                let connection = self.hypervisor.connection();
                self.notice = Some(notice::ended(action, &outcome, connection));
                self.take_list(list);
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

mod actions;
#[cfg(test)]
mod actions_tests;
mod console;
#[cfg(test)]
mod tests;
