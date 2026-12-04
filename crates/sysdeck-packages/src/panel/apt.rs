//! apt's repositories, which PackageKit does not list: they are read from their files, which
//! anyone may read, and what changes them is `sysdeck-repod`. One of them is a line or a stanza,
//! and it is told back by its exact text, so only what was seen is changed or deleted.

use sysdeck_core::repository::{
    Family, PREFIX,
    apt::{Entry, value},
};
use sysdeck_packagekit::{Repo, clean};

use super::{PackagesPanel, Repos, add::family};
use crate::{act::Act, job::Request};

const FOLDER: &str = "sources.list.d/";

/// The line of the list: the file, and what the repository is.
fn listed(entry: &Entry) -> Repo {
    let section = &entry.block.section;
    let said: Vec<&str> = ["Types", "URIs", "Suites", "Components"]
        .iter()
        .filter_map(|key| value(section, key))
        .collect();
    let file = entry.file.strip_prefix(FOLDER).unwrap_or(&entry.file);
    Repo {
        id: file.to_owned(),
        description: clean(&said.join(" "), 300, false),
        enabled: entry.block.enabled(),
    }
}

/// The name of the repository, if sysdeck added it: then its key goes with it.
fn added(file: &str) -> Option<&str> {
    file.strip_prefix(FOLDER)?
        .strip_prefix(PREFIX)?
        .strip_suffix(".sources")
}

impl PackagesPanel {
    pub(crate) fn apt(&self) -> bool {
        self.daemon.as_ref().and_then(family) == Some(Family::Apt)
    }

    /// Asks for the repositories, from whoever has them.
    pub(super) fn read_repos(&mut self) -> bool {
        let request = if self.apt() {
            Request::AptRepos
        } else {
            Request::Repos
        };
        self.send(request)
    }

    pub(super) fn take_apt(&mut self, entries: Vec<Entry>) {
        if let Some(repos) = &mut self.repos {
            repos.list = Some(Ok(entries.iter().map(listed).collect()));
            repos.apt = entries;
            repos.step(0);
        }
    }

    pub(super) fn current_apt(&self) -> Option<Entry> {
        let Repos { apt, selected, .. } = self.repos.as_ref()?;
        apt.get(*selected).cloned()
    }

    pub(super) fn ask_to_delete_apt(&mut self) {
        let Some(entry) = self.current_apt() else {
            return;
        };
        match added(&entry.file) {
            Some(name) => self.start(Act::RemoveAdded(name.to_owned())),
            None => self.start(Act::AptDelete {
                file: entry.file,
                was: entry.block.text,
            }),
        }
    }

    pub(super) fn ask_to_toggle_apt(&mut self) {
        let Some(entry) = self.current_apt() else {
            return;
        };
        self.start(Act::AptToggle {
            enabled: !entry.block.enabled(),
            file: entry.file,
            was: entry.block.text,
        });
    }
}
