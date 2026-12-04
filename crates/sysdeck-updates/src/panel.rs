//! The Updates panel's state and keys. Drawing is in [`crate::draw`].

use std::{collections::HashSet, sync::Arc};

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_packagekit::{Daemon, Error, Offline, PackageId, Plan, Restart, UpdateDetail};
use sysdeck_packagekit_view::Activity;
use sysdeck_panel::Scroll;
use tokio::sync::mpsc;

use crate::{
    job::{Request, Work},
    model::{Update, sort},
    source::{Live, Source},
};

mod change;
mod offline;
mod view;
mod whole;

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
    /// The question before not installing at the next start what was downloaded.
    AskingUnschedule,
    /// An upgrade left to the user, waiting for a yes to write its command.
    ByHand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub ids: Vec<PackageId>,
    pub plan: Plan,
    /// The worst restart that any of them is known to ask for.
    pub restart: Restart,
    /// Some of them have not said what they ask for.
    pub restart_unknown: bool,
    /// Downloaded now and installed at the next start.
    pub offline: bool,
}

pub struct UpdatesPanel {
    source: Arc<dyn Source>,
    pub(crate) state: State,
    pub(crate) daemon: Option<Daemon>,
    pub(crate) offline: Offline,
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
    /// The updates whose detail has been asked for and not answered.
    pub(crate) asking: HashSet<PackageId>,
    pub(crate) stage: Stage,
    /// What is being done, or was just done, until the user closes it.
    pub(crate) activity: Option<Activity>,
    /// Whether the simulation being made is for the next start.
    offline_asked: bool,
    /// A command to be written in the terminal, until the shell takes it.
    command: Option<String>,
    /// The restart that the update being made asks for, to say it when it is done.
    restart_asked: (Restart, bool),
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
            offline: Offline::default(),
            updates: vec![],
            marked: HashSet::new(),
            selected: 0,
            scroll: Scroll::default(),
            security_only: false,
            detail: None,
            detail_scroll: Scroll::default(),
            asking: HashSet::new(),
            stage: Stage::Idle,
            activity: None,
            offline_asked: false,
            command: None,
            restart_asked: (Restart::None, false),
            notice: None,
            requests,
            waiting: Some(waiting),
        }
    }

    /// Whether the updates are decided somewhere else (a configuration), so none is made here.
    pub(crate) fn declarative(&self) -> bool {
        self.daemon.as_ref().is_some_and(Daemon::declarative)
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

    /// Opens the update under the cursor, and asks what it is about if that is not known.
    fn open_detail(&mut self) {
        self.detail = self.current().cloned();
        let Some(update) = &self.detail else {
            return;
        };
        if update.detail.is_some() {
            return;
        }
        let id = update.id().clone();
        if !self.asking.contains(&id) && self.send(Request::Detail(id.clone())) {
            self.asking.insert(id);
        }
    }

    /// The list is not sorted again, so the cursor stays on its line.
    fn take_detail(&mut self, id: &PackageId, result: Result<Option<UpdateDetail>, Error>) {
        self.asking.remove(id);
        let detail = match result {
            Ok(Some(detail)) => detail,
            Ok(None) => return,
            Err(error) => {
                self.notice = Some((t!("failed", error = error.to_string()).into_owned(), false));
                return;
            }
        };
        let open = self.detail.iter_mut();
        for update in self.updates.iter_mut().chain(open).filter(|u| u.id() == id) {
            update.detail = Some(detail.clone());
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
}

#[cfg(test)]
mod tests;
