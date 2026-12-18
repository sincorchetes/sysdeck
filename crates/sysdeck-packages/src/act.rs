//! What can be asked to change: packages, or a repository.

use std::borrow::Cow;

use rust_i18n::t;
use sysdeck_core::{
    daemon::NewRepository,
    repository::{PREFIX, edit::Changes},
};
use sysdeck_packagekit::{Change, Details, PackageId, clean};

use crate::file::Pin;

/// Most names written out in the question about several packages.
const NAMED: usize = 12;

/// A package that is a file, and what it says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub path: String,
    pub name: String,
    pub version: String,
    /// Its summary and size, to be read before saying yes.
    pub about: String,
    /// Only trusted: nothing unsigned goes in without being asked for by name.
    pub trusted: bool,
    /// The file as it was when the user typed its path: it is checked again right before
    /// PackageKit is asked to read it.
    pub pin: Pin,
}

impl PackageFile {
    pub fn new(path: String, id: Option<&PackageId>, details: &Details, pin: Pin) -> Self {
        let file = path.rsplit('/').next().unwrap_or_default();
        Self {
            name: id.map_or_else(|| clean(file, 100, false), |id| id.name().to_owned()),
            version: id.map_or_else(String::new, |id| id.version().to_owned()),
            about: format!(
                "{}  ({:.1} MiB)",
                details.summary,
                details.size as f64 / 1_048_576.0
            ),
            path,
            trusted: true,
            pin,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Packages(Change),
    /// Install a package file.
    File(PackageFile),
    Enable {
        repo: String,
        enabled: bool,
    },
    /// Removing a repository may take packages with it, which the simulation shows first.
    RemoveRepo(String),
    /// Add a repository, through `sysdeck-repod`.
    AddRepo {
        new: NewRepository,
        fingerprint: String,
    },
    /// Change a repository that is there, through `sysdeck-repod`.
    Edit {
        repo: String,
        changes: Changes,
        /// What each change was and would be.
        details: Vec<String>,
    },
    /// Remove a repository that sysdeck added, by its name.
    RemoveAdded(String),
    /// Change one apt repository: `was` is its entry in `file`, as it was read.
    AptEdit {
        file: String,
        was: String,
        changes: Changes,
        details: Vec<String>,
    },
    /// Switch one apt repository on or off.
    AptToggle {
        file: String,
        was: String,
        enabled: bool,
    },
    /// Have the package manager read its repositories again. It changes no package.
    Refresh,
    /// Take one apt repository out of its file.
    AptDelete {
        file: String,
        was: String,
    },
}

impl Act {
    /// Whether PackageKit can simulate it: enabling changes no package, and what sysdeck adds
    /// or removes is not its transaction.
    pub fn simulated(&self) -> bool {
        matches!(
            self,
            Self::Packages(_) | Self::RemoveRepo(_) | Self::File(_)
        )
    }

    pub fn is_about_repos(&self) -> bool {
        !matches!(self, Self::Packages(_) | Self::File(_) | Self::Refresh)
    }

    /// The title of the box that asks, and the question in it.
    pub fn question(&self) -> (String, String) {
        if let Some((change, count)) = self.many() {
            let (title, question) = match change {
                Change::Remove(_) => (
                    t!("remove_title"),
                    t!("remove_many_question", count = count),
                ),
                _ => (
                    t!("install_title"),
                    t!("install_many_question", count = count),
                ),
            };
            return (title.into_owned(), question.into_owned());
        }
        let (title, question) = self.question_of_one();
        (title.into_owned(), question.into_owned())
    }

    /// The title and the question for one thing: what it is called and which version.
    fn question_of_one(&self) -> (Cow<'static, str>, Cow<'static, str>) {
        let (name, version) = self.named();
        match self {
            Self::Packages(Change::Remove(_)) => (
                t!("remove_title"),
                t!("remove_question", name = name, version = version),
            ),
            Self::Packages(Change::Replace(_)) => (
                t!("replace_title"),
                t!("replace_question", name = name, version = version),
            ),
            Self::Packages(Change::Install(_) | Change::Update(_)) => (
                t!("install_title"),
                t!("install_question", name = name, version = version),
            ),
            Self::Enable { enabled: true, .. } | Self::AptToggle { enabled: true, .. } => {
                (t!("enable_title"), t!("enable_question", name = name))
            }
            Self::Enable { enabled: false, .. } | Self::AptToggle { enabled: false, .. } => {
                (t!("disable_title"), t!("disable_question", name = name))
            }
            Self::RemoveRepo(_) | Self::RemoveAdded(_) => {
                (t!("remove_title"), t!("repo_remove_question", name = name))
            }
            Self::AddRepo { .. } => (t!("add_title"), t!("add_question", name = name)),
            Self::File(_) => (
                t!("install_title"),
                t!("file_question", name = name, version = version),
            ),
            Self::Refresh => (t!("refresh_title"), "".into()),
            Self::AptDelete { .. } => (t!("remove_title"), t!("apt_delete_question", name = name)),
            Self::Edit { .. } | Self::AptEdit { .. } => (
                t!("edit_title", name = name),
                t!("edit_question", name = name),
            ),
        }
    }

    /// What is said while it is made.
    pub fn doing(&self) -> String {
        if let Some((change, count)) = self.many() {
            return match change {
                Change::Remove(_) => t!("removing_many", count = count),
                _ => t!("installing_many", count = count),
            }
            .into_owned();
        }
        let (name, _) = self.named();
        match self {
            Self::Packages(Change::Remove(_))
            | Self::RemoveRepo(_)
            | Self::RemoveAdded(_)
            | Self::AptDelete { .. } => {
                t!("removing", name = name)
            }
            Self::Packages(Change::Replace(_)) => t!("replacing", name = name),
            Self::Packages(Change::Install(_) | Change::Update(_)) => {
                t!("installing", name = name)
            }
            Self::AddRepo { .. } => t!("adding", name = name),
            Self::Edit { .. } | Self::AptEdit { .. } => t!("editing", name = name),
            Self::File(_) => t!("installing", name = name),
            Self::Refresh => t!("refreshing_lists"),
            Self::Enable { enabled: true, .. } | Self::AptToggle { enabled: true, .. } => {
                t!("enabling", name = name)
            }
            Self::Enable { enabled: false, .. } | Self::AptToggle { enabled: false, .. } => {
                t!("disabling", name = name)
            }
        }
        .into_owned()
    }

    /// What is said when it went well.
    pub fn done(&self) -> String {
        if let Some((change, count)) = self.many() {
            return match change {
                Change::Remove(_) => t!("removed_many", count = count),
                _ => t!("installed_many", count = count),
            }
            .into_owned();
        }
        let (name, _) = self.named();
        match self {
            Self::Packages(Change::Remove(_))
            | Self::RemoveRepo(_)
            | Self::RemoveAdded(_)
            | Self::AptDelete { .. } => {
                t!("removed", name = name)
            }
            Self::Packages(Change::Replace(_)) => t!("replaced", name = name),
            Self::Packages(Change::Install(_) | Change::Update(_)) => {
                t!("installed_done", name = name)
            }
            Self::AddRepo { .. } => t!("added_done", name = name),
            Self::Edit { .. } | Self::AptEdit { .. } => t!("edited_done", name = name),
            Self::File(_) => t!("installed_done", name = name),
            Self::Refresh => t!("refreshed_lists"),
            Self::Enable { enabled: true, .. } | Self::AptToggle { enabled: true, .. } => {
                t!("enabled_done", name = name)
            }
            Self::Enable { enabled: false, .. } | Self::AptToggle { enabled: false, .. } => {
                t!("disabled_done", name = name)
            }
        }
        .into_owned()
    }

    /// A change of several packages, and how many.
    fn many(&self) -> Option<(&Change, usize)> {
        match self {
            Self::Packages(change) if change.ids().len() > 1 => Some((change, change.ids().len())),
            _ => None,
        }
    }

    /// What has to be read before saying yes.
    pub fn details(&self) -> Vec<String> {
        if let Some((change, count)) = self.many() {
            let names: Vec<&str> = change
                .ids()
                .iter()
                .take(NAMED)
                .map(PackageId::name)
                .collect();
            let mut text = names.join(", ");
            if count > names.len() {
                text.push_str(&t!("and_more", count = count - names.len()));
            }
            return vec![text];
        }
        match self {
            Self::File(file) => vec![
                file.path.clone(),
                file.about.clone(),
                t!("file_window_note").into_owned(),
            ],
            Self::AddRepo { new, fingerprint } => vec![
                format!("{PREFIX}{}  {}", new.name, new.url),
                t!("add_fingerprint", fingerprint = fingerprint).into_owned(),
                t!("add_compare").into_owned(),
            ],
            Self::Edit { details, .. } | Self::AptEdit { details, .. } => details.clone(),
            Self::AptDelete { was, .. } | Self::AptToggle { was, .. } => was
                .lines()
                .take(NAMED)
                .map(|line| clean(line, 200, false))
                .collect(),
            _ => vec![],
        }
    }

    /// The name and version it is about: the panel changes one thing at a time.
    fn named(&self) -> (&str, &str) {
        match self {
            Self::Packages(change) => change
                .ids()
                .first()
                .map_or(("", ""), |id: &PackageId| (id.name(), id.version())),
            Self::Enable { repo, .. } | Self::RemoveRepo(repo) => (repo, ""),
            Self::AddRepo { new, .. } => (&new.name, ""),
            Self::Edit { repo, .. } => (repo, ""),
            Self::AptEdit { file, .. }
            | Self::AptDelete { file, .. }
            | Self::AptToggle { file, .. } => (file, ""),
            Self::File(file) => (&file.name, &file.version),
            Self::Refresh => ("", ""),
            Self::RemoveAdded(name) => (name, ""),
        }
    }
}
