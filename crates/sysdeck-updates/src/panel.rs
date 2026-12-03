//! The Updates panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, collections::HashSet, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_packagekit::{Daemon, Error, Exit, Package, PackageId, Progress, Restart};
use sysdeck_panel::{Focus, Job, PAGE, PanelView, Scroll, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID, draw,
    job::{self, Finished, Message, Request, Work},
    model::{Plan, Update, declarative, sort, worst_restart},
    source::{Live, Source},
};

/// Requests that can wait for the job: a person asks for a few things at a time.
const QUEUED: usize = 8;

/// What the panel is doing about the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Loading,
    Ready,
    /// PackageKit is not on this machine, or not running and not startable.
    Unavailable,
    Failed(String),
}

/// What a change is waiting for, from the simulation to the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Idle,
    /// The simulation of these is being made.
    Planning(Vec<PackageId>),
    /// The simulation is shown, waiting for a yes.
    Confirming(Confirm),
    Working(Work),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub ids: Vec<PackageId>,
    pub plan: Plan,
    /// The worst restart that any of them asks for.
    pub restart: Restart,
}

pub struct UpdatesPanel {
    source: Arc<dyn Source>,
    pub(crate) state: State,
    pub(crate) daemon: Option<Daemon>,
    pub(crate) updates: Vec<Update>,
    /// What the user marked to update.
    pub(crate) marked: HashSet<PackageId>,
    /// The line the cursor is on, in what [`UpdatesPanel::visible`] gives.
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
    pub(crate) security_only: bool,
    /// The update whose text is shown, if one is open.
    pub(crate) detail: Option<Update>,
    pub(crate) detail_scroll: Scroll,
    pub(crate) stage: Stage,
    pub(crate) progress: Option<Progress>,
    /// The restart that the update being made asks for, to say it when it is done.
    restart_asked: Restart,
    /// What the last thing said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    requests: mpsc::Sender<Request>,
    /// The other end of `requests`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Request>>,
}

impl Default for UpdatesPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdatesPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Live::default()))
    }

    pub(crate) fn with(source: Arc<dyn Source>) -> Self {
        let (requests, waiting) = mpsc::channel(QUEUED);
        Self {
            source,
            state: State::Idle,
            daemon: None,
            updates: vec![],
            marked: HashSet::new(),
            selected: 0,
            scroll: Scroll::default(),
            security_only: false,
            detail: None,
            detail_scroll: Scroll::default(),
            stage: Stage::Idle,
            progress: None,
            restart_asked: Restart::None,
            notice: None,
            requests,
            waiting: Some(waiting),
        }
    }

    /// Whether the updates are decided somewhere else (a configuration), so none is made here.
    pub(crate) fn declarative(&self) -> bool {
        self.daemon.as_ref().is_some_and(declarative)
    }

    /// The updates the filter lets through.
    pub(crate) fn visible(&self) -> Vec<&Update> {
        self.updates
            .iter()
            .filter(|u| !self.security_only || u.is_security())
            .collect()
    }

    fn current(&self) -> Option<&Update> {
        self.visible().get(self.selected).copied()
    }

    fn send(&mut self, request: Request) -> bool {
        let sent = self.requests.try_send(request).is_ok();
        if !sent {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        sent
    }

    fn read(&mut self) {
        if self.updates.is_empty() {
            self.state = State::Loading;
        }
        if !self.send(Request::Read) && self.updates.is_empty() {
            self.state = State::Idle;
        }
    }

    fn step(&mut self, delta: isize) {
        let last = self.visible().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    fn mark_current(&mut self) {
        let Some(id) = self.current().map(|u| u.id().clone()) else {
            return;
        };
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
        self.step(1);
    }

    /// Marks everything shown, or, when it all is marked already, nothing.
    fn mark_all(&mut self) {
        let shown: Vec<PackageId> = self.visible().iter().map(|u| u.id().clone()).collect();
        if shown.iter().all(|id| self.marked.contains(id)) {
            shown.iter().for_each(|id| {
                self.marked.remove(id);
            });
        } else {
            self.marked.extend(shown);
        }
    }

    /// What `u` would update: what is marked, or, with nothing marked, the update under the cursor.
    pub(crate) fn targets(&self) -> Vec<PackageId> {
        let marked: Vec<PackageId> = self
            .updates
            .iter()
            .filter(|u| self.marked.contains(u.id()))
            .map(|u| u.id().clone())
            .collect();
        if marked.is_empty() {
            self.current().map(|u| u.id().clone()).into_iter().collect()
        } else {
            marked
        }
    }

    fn start_update(&mut self) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
            return;
        }
        let ids = self.targets();
        if ids.is_empty() {
            return;
        }
        if self.send(Request::Plan(ids.clone())) {
            self.stage = Stage::Planning(ids);
        }
    }

    fn start_refresh(&mut self) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if self.send(Request::Refresh) {
            self.stage = Stage::Working(Work::Refresh);
            self.progress = None;
        }
    }

    /// A key while the question waits for a yes. Anything but a yes is a no.
    fn answer(&mut self, code: KeyCode) {
        let Stage::Confirming(confirm) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return;
        };
        if matches!(code, KeyCode::Char('y' | 'Y')) && self.send(Request::Apply(confirm.ids)) {
            self.stage = Stage::Working(Work::Update);
            self.progress = None;
            self.restart_asked = confirm.restart;
        }
    }

    fn type_in_detail(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Char('q' | 'h') | KeyCode::Left | KeyCode::Enter => {
                self.detail = None;
                self.detail_scroll.reset();
            }
            code => {
                self.detail_scroll.handle_key(code);
            }
        }
    }

    fn take_updates(&mut self, result: Result<Vec<Update>, Error>) {
        match result {
            Ok(mut updates) => {
                sort(&mut updates);
                // What was marked and is no longer an update (it was made) is forgotten.
                self.marked
                    .retain(|id| updates.iter().any(|u| u.id() == id));
                self.updates = updates;
                self.state = State::Ready;
                let last = self.visible().len().saturating_sub(1);
                self.selected = self.selected.min(last);
            }
            Err(error) => self.fail(&error),
        }
    }

    fn fail(&mut self, error: &Error) {
        if self.updates.is_empty() {
            self.state = match error {
                Error::Unavailable => State::Unavailable,
                other => State::Failed(other.to_string()),
            };
        } else {
            self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
        }
    }

    fn take_plan(&mut self, ids: &[PackageId], result: Result<Vec<Package>, Error>) {
        let Stage::Planning(asked) = &self.stage else {
            return;
        };
        if asked != ids {
            return;
        }
        match result {
            Ok(packages) => {
                let chosen = self.updates.iter().filter(|u| ids.contains(u.id()));
                self.stage = Stage::Confirming(Confirm {
                    ids: ids.to_vec(),
                    plan: Plan::of(&packages),
                    restart: worst_restart(chosen),
                });
            }
            Err(error) => {
                self.stage = Stage::Idle;
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
            }
        }
    }

    fn take_done(&mut self, work: Work, result: Result<Finished, Error>) {
        self.stage = Stage::Idle;
        self.progress = None;
        self.notice = Some(match result {
            Err(error) => (t!("failed", error = error.to_string()).into_owned(), false),
            Ok(Finished {
                exit: Exit::Success,
                ..
            }) => match work {
                Work::Refresh => (t!("refreshed").into_owned(), true),
                Work::Update => (done_text(self.restart_asked), true),
            },
            Ok(Finished {
                exit: Exit::Cancelled,
                ..
            }) => (t!("cancelled").into_owned(), false),
            Ok(Finished { exit, error }) => {
                let words = error.unwrap_or_default();
                let text = if exit == Exit::NeedsSomethingElse {
                    t!("needs_more", error = words)
                } else {
                    t!("failed", error = words)
                };
                (text.into_owned(), false)
            }
        });
    }
}

/// What is said when the updates were made: and a restart, if one is needed.
fn done_text(restart: Restart) -> String {
    match restart {
        Restart::None => t!("done"),
        Restart::Application => t!("done_app"),
        Restart::Session => t!("done_session"),
        Restart::System => t!("done_system"),
    }
    .into_owned()
}

impl PanelView for UpdatesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f019}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_updates"),
            vec![
                Shortcut::new("j/k PgUp/PgDn", t!("key_move")),
                Shortcut::new("Space", t!("key_mark")),
                Shortcut::new("a", t!("key_all")),
                Shortcut::new("Enter", t!("key_detail")),
                Shortcut::new("u", t!("key_update")),
                Shortcut::new("r", t!("key_refresh")),
                Shortcut::new("s", t!("key_security")),
                Shortcut::new("c", t!("key_cancel")),
            ],
        )]
    }

    /// PackageKit is only asked once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(requests) = self.waiting.take() else {
            return vec![];
        };
        self.read();
        vec![job::job(Arc::clone(&self.source), requests)]
    }

    /// While the detail of an update or the question is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.detail.is_some() || matches!(self.stage, Stage::Confirming(_))
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if matches!(self.stage, Stage::Confirming(_)) {
            self.answer(code);
            return vec![];
        }
        if self.detail.is_some() {
            self.type_in_detail(code);
            return vec![];
        }
        if self.stage != Stage::Idle {
            // Something is being done: the only thing to ask for is to stop it.
            if code == KeyCode::Char('c') {
                self.send(Request::Cancel);
            }
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::PageUp => self.step(-isize::try_from(PAGE).unwrap_or(10)),
            KeyCode::Home | KeyCode::Char('g') => self.selected = 0,
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.visible().len().saturating_sub(1);
            }
            KeyCode::Char(' ') => self.mark_current(),
            KeyCode::Char('a') => self.mark_all(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                self.detail = self.current().cloned();
            }
            KeyCode::Char('s') => {
                self.security_only = !self.security_only;
                self.selected = 0;
            }
            KeyCode::Char('u') => self.start_update(),
            // Before there is a list, `r` looks again at whether PackageKit is there.
            KeyCode::Char('r') if self.state != State::Ready => self.read(),
            KeyCode::Char('r') => self.start_refresh(),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        matches!(self.stage, Stage::Idle)
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if self.detail.is_some() {
            return vec![];
        }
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
            Message::Daemon(Ok(daemon)) => self.daemon = Some(daemon),
            Message::Daemon(Err(error)) => self.fail(&error),
            Message::Updates(result) => self.take_updates(result),
            Message::Plan { ids, result } => self.take_plan(&ids, result),
            Message::Progress(progress) => {
                if matches!(self.stage, Stage::Working(_)) {
                    self.progress = Some(progress);
                }
            }
            Message::Done { work, result } => self.take_done(work, result),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
