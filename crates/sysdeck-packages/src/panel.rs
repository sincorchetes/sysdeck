//! The Packages panel's state and its list. The open package is in [`open`], the change in
//! [`change`], and drawing in [`crate::draw`].

use std::sync::Arc;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::daemon::NewRepository;
use sysdeck_packagekit::{Daemon, Error, Info, Package, Plan};
use sysdeck_packagekit_view::Activity;
use sysdeck_panel::{PAGE, Scroll};
use tokio::sync::mpsc;

use crate::{
    act::{Act, PackageFile},
    file::{Pin, Trust},
    job::Request,
    source::{Live, Query, Source},
};

mod add;
mod apt;
mod byhand;
mod change;
mod edit;
mod file;
mod marks;
mod open;
mod origins;
mod repos;
mod view;

pub use add::AddRepo;
pub use edit::EditRepo;
pub use file::FileBox;
pub use open::Open;
pub use origins::Picker;
pub use repos::Repos;

/// Requests that can wait for the job: a person asks for a few things at a time.
const QUEUED: usize = 8;
/// Longest search, as PackageKit's client takes it.
const MAX_SEARCH: usize = 100;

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
    /// The simulation of this is being made.
    Planning(Act),
    /// The question is shown, with the simulation if there is one, waiting for a yes.
    Confirming(Act, Option<Plan>),
    Working,
    /// The key of a repository to add is being fetched.
    Fetching(NewRepository),
    /// What a repository says is being read, to edit it.
    Reading(String),
    /// What a package file says it is, being read.
    ReadingFile(String),
    /// A file that nothing signs, and the word being typed to install it.
    Untrusted(PackageFile, String),
    /// The command of a change that is left to the user, waiting for a yes.
    ByHand(String),
}

pub struct PackagesPanel {
    source: Arc<dyn Source>,
    pub(crate) state: State,
    pub(crate) daemon: Option<Daemon>,
    pub(crate) query: Query,
    pub(crate) packages: Vec<Package>,
    /// The marked packages, in the order they were marked, whatever the list shows.
    pub(crate) marked: Vec<Package>,
    /// Only the marked ones are listed.
    pub(crate) only_marked: bool,
    /// The repository the list is narrowed to, and what of the list is its own.
    pub(crate) origin: Option<String>,
    shown: Vec<Package>,
    /// The box where that repository is chosen.
    pub(crate) picker: Option<Picker>,
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
    /// The search being typed.
    pub(crate) typing: Option<String>,
    /// A file handed over before PackageKit said what it is.
    pending_file: Option<String>,
    /// The file whose details are being read, as it was when its path was typed.
    pub(crate) file_pin: Option<Pin>,
    /// How strictly the folders of a package file are examined.
    pub(crate) trust: Trust,
    /// The path of a package file to install.
    pub(crate) file_box: Option<FileBox>,
    pub(crate) open: Option<Open>,
    /// The repositories, while they are looked at.
    pub(crate) repos: Option<Repos>,
    /// The form of a repository to add.
    pub(crate) adding: Option<AddRepo>,
    /// The form of a repository being edited.
    pub(crate) editing: Option<EditRepo>,
    pub(crate) stage: Stage,
    /// What is being done, or was just done, until the user closes it.
    pub(crate) activity: Option<Activity>,
    /// What the last thing said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    /// The change being made.
    made: Option<Act>,
    /// A command to be written in the terminal, until the shell takes it.
    command: Option<String>,
    requests: mpsc::Sender<Request>,
    /// The other end of `requests`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Request>>,
}

pub(crate) fn installed(package: &Package) -> bool {
    package.info == Info::Installed
}

impl PackagesPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Live::default()))
    }

    pub(crate) fn with(source: Arc<dyn Source>) -> Self {
        let (requests, waiting) = mpsc::channel(QUEUED);
        Self {
            source,
            state: State::Idle,
            daemon: None,
            query: Query::Installed,
            packages: vec![],
            marked: vec![],
            only_marked: false,
            origin: None,
            shown: vec![],
            picker: None,
            selected: 0,
            scroll: Scroll::default(),
            typing: None,
            pending_file: None,
            file_pin: None,
            trust: Trust::default(),
            file_box: None,
            open: None,
            repos: None,
            adding: None,
            editing: None,
            stage: Stage::Idle,
            activity: None,
            notice: None,
            made: None,
            command: None,
            requests,
            waiting: Some(waiting),
        }
    }

    /// Whether only the whole system is updated (pacman).
    pub(crate) fn whole(&self) -> bool {
        self.daemon
            .as_ref()
            .is_some_and(Daemon::whole_upgrades_only)
    }

    pub(crate) fn declarative(&self) -> bool {
        self.daemon.as_ref().is_some_and(Daemon::declarative)
    }

    fn send(&mut self, request: Request) -> bool {
        let sent = self.requests.try_send(request).is_ok();
        if !sent {
            self.notice = Some((t!("busy").into_owned(), false));
        }
        sent
    }

    /// Reads the list of `query`, from the top.
    fn show(&mut self, query: Query) {
        if self.send(Request::List(query.clone())) {
            // The same list read again stays narrowed; another one starts whole.
            if query != self.query {
                self.origin = None;
            }
            self.query = query;
            self.packages.clear();
            self.shown.clear();
            self.only_marked = false;
            self.selected = 0;
            self.state = State::Loading;
        }
    }

    fn step(&mut self, delta: isize) {
        let last = self.visible().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    fn type_in_list(&mut self, code: KeyCode) {
        let page = isize::try_from(PAGE).unwrap_or(10);
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(page),
            KeyCode::PageUp => self.step(-page),
            KeyCode::Home | KeyCode::Char('g') => self.selected = 0,
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.visible().len().saturating_sub(1);
            }
            KeyCode::Char('/') => self.typing = Some(String::new()),
            KeyCode::Char('a') => self.show(Query::Installed),
            KeyCode::Char('R') => self.open_repos(),
            KeyCode::Char(' ') => self.toggle_mark(),
            KeyCode::Char('i') => self.ask_for_chosen(false),
            KeyCode::Char('x') => self.ask_for_chosen(true),
            KeyCode::Char('m') => self.toggle_only_marked(),
            KeyCode::Char('o') => self.open_picker(),
            KeyCode::Char('f') => self.open_file_box(),
            KeyCode::Char('u') => self.clear_marks(),
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => self.open_current(),
            _ => {}
        }
    }

    fn type_in_search(&mut self, code: KeyCode) {
        let Some(text) = &mut self.typing else {
            return;
        };
        match code {
            KeyCode::Esc => self.typing = None,
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) if !c.is_control() && text.chars().count() < MAX_SEARCH => {
                text.push(c);
            }
            KeyCode::Enter => {
                let text = text.trim().to_owned();
                self.typing = None;
                if !text.is_empty() {
                    self.show(Query::Search(text));
                }
            }
            _ => {}
        }
    }

    fn take_list(&mut self, query: &Query, result: Result<Vec<Package>, Error>) {
        // An answer to a list that is no longer wanted is dropped.
        if *query != self.query {
            return;
        }
        match result {
            Ok(mut packages) => {
                packages.sort_by(|a, b| {
                    a.id.name()
                        .cmp(b.id.name())
                        .then_with(|| installed(b).cmp(&installed(a)))
                });
                self.packages = packages;
                self.state = State::Ready;
                let chosen = self.origin.take();
                self.filter_by(chosen);
                self.step(0);
            }
            Err(error) => self.fail(&error),
        }
    }

    fn fail(&mut self, error: &Error) {
        self.state = match error {
            Error::Unavailable => State::Unavailable,
            other => State::Failed(other.to_string()),
        };
    }
}

#[cfg(test)]
mod tests;
