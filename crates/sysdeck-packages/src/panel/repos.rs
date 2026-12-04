//! The repositories, over the list of packages: enable, disable and remove, where the package
//! manager can.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::repository::{PREFIX, apt};
use sysdeck_packagekit::{Daemon, EDIT_REPOS_COMMAND, Error, Repo};
use sysdeck_panel::{PAGE, Scroll};

use super::{PackagesPanel, Stage};
use crate::act::Act;

#[derive(Default)]
pub struct Repos {
    /// `None` until PackageKit answers.
    pub(crate) list: Option<Result<Vec<Repo>, String>>,
    /// With apt, the entry behind each line of the list.
    pub(crate) apt: Vec<apt::Entry>,
    /// Whether something changed, so the package lists are behind the repositories.
    pub(crate) changed: bool,
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
}

impl Repos {
    pub(crate) fn all(&self) -> &[Repo] {
        match &self.list {
            Some(Ok(repos)) => repos,
            _ => &[],
        }
    }

    pub(super) fn step(&mut self, delta: isize) {
        let last = self.all().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }
}

impl PackagesPanel {
    fn daemon_can(&self, can: fn(&Daemon) -> bool) -> bool {
        self.daemon.as_ref().is_some_and(can)
    }

    fn refuse(&mut self, why: String) {
        self.notice = Some((why, false));
    }

    pub(super) fn open_repos(&mut self) {
        if !self.apt() && !self.daemon_can(Daemon::lists_repos) {
            self.refuse(t!("repos_unsupported").into_owned());
        } else if self.read_repos() {
            self.repos = Some(Repos::default());
        }
    }

    pub(super) fn type_in_repos(&mut self, code: KeyCode) {
        let Some(repos) = &mut self.repos else {
            return;
        };
        let page = isize::try_from(PAGE).unwrap_or(10);
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('q' | 'h') => self.close_repos(),
            KeyCode::Down | KeyCode::Char('j') => repos.step(1),
            KeyCode::Up | KeyCode::Char('k') => repos.step(-1),
            KeyCode::PageDown => repos.step(page),
            KeyCode::PageUp => repos.step(-page),
            KeyCode::Char('r') => {
                self.read_repos();
            }
            KeyCode::Char('e') if self.whole() => {
                self.stage = Stage::ByHand(EDIT_REPOS_COMMAND.to_owned());
            }
            KeyCode::Char(' ' | 'x' | 'n') | KeyCode::Enter if self.whole() => {
                self.refuse(t!("repos_read_only").into_owned());
            }
            KeyCode::Char(' ') | KeyCode::Enter if self.apt() => self.ask_to_toggle_apt(),
            KeyCode::Char('x') if self.apt() => self.ask_to_delete_apt(),
            KeyCode::Char('e') if self.apt() => self.open_edit_apt(),
            KeyCode::Char(' ') | KeyCode::Enter => self.ask_to_toggle(),
            KeyCode::Char('x') => self.ask_to_remove_repo(),
            KeyCode::Char('n') => self.open_add_repo(),
            KeyCode::Char('e') => {
                if let Some(repo) = self.current_repo() {
                    self.open_edit_repo(repo.id);
                }
            }
            _ => {}
        }
    }

    fn current_repo(&self) -> Option<Repo> {
        let repos = self.repos.as_ref()?;
        repos.all().get(repos.selected).cloned()
    }

    fn ask_to_toggle(&mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        if !self.daemon_can(Daemon::enables_repos) {
            return self.refuse(t!("repo_enable_unsupported").into_owned());
        }
        self.start(Act::Enable {
            enabled: !repo.enabled,
            repo: repo.id,
        });
    }

    fn ask_to_remove_repo(&mut self) {
        let Some(repo) = self.current_repo() else {
            return;
        };
        // What sysdeck added is removed by its own service.
        if let Some(name) = repo.id.strip_prefix(PREFIX) {
            return self.start(Act::RemoveAdded(name.to_owned()));
        }
        if !self.daemon_can(Daemon::removes_repos) {
            return self.refuse(t!("repo_remove_unsupported").into_owned());
        }
        self.start(Act::RemoveRepo(repo.id));
    }

    /// Leaving them after a change has the lists of packages read, so what a repository offers
    /// can be found.
    fn close_repos(&mut self) {
        if self.repos.take().is_some_and(|repos| repos.changed) {
            self.refresh();
        }
    }

    /// Changes the list as a change that went well did. `r` reads it again.
    pub(super) fn show_made(&mut self, act: &Act) {
        let Some(Repos {
            list: Some(Ok(list)),
            selected,
            ..
        }) = &mut self.repos
        else {
            return;
        };
        match act {
            Act::Enable { repo, enabled } => {
                list.iter_mut()
                    .filter(|r| r.id == *repo)
                    .for_each(|r| r.enabled = *enabled);
            }
            Act::RemoveRepo(repo) => list.retain(|r| r.id != *repo),
            Act::RemoveAdded(name) => list.retain(|r| r.id != format!("{PREFIX}{name}")),
            Act::AddRepo { new, .. } => {
                list.extend(Repo::parse(
                    &format!("{PREFIX}{}", new.name),
                    &new.url,
                    true,
                ));
                list.sort_by(|a, b| a.id.cmp(&b.id));
            }
            Act::Edit { repo, changes, .. } => {
                for shown in list.iter_mut().filter(|r| r.id == *repo) {
                    for (key, value) in &changes.0 {
                        match key.as_str() {
                            "name" => shown.description.clone_from(value),
                            "enabled" => shown.enabled = value != "0",
                            _ => {}
                        }
                    }
                }
            }
            // apt's files say what is now there: they are read again.
            Act::Packages(_)
            | Act::File(_)
            | Act::Refresh
            | Act::AptEdit { .. }
            | Act::AptDelete { .. }
            | Act::AptToggle { .. } => {}
        }
        *selected = (*selected).min(list.len().saturating_sub(1));
    }

    pub(super) fn take_repos(&mut self, result: Result<Vec<Repo>, Error>) {
        if let Some(repos) = &mut self.repos {
            repos.list = Some(
                result
                    .map(|mut list| {
                        list.sort_by(|a, b| a.id.cmp(&b.id));
                        list
                    })
                    .map_err(|e| e.to_string()),
            );
            repos.selected = repos.selected.min(repos.all().len().saturating_sub(1));
        }
    }
}
