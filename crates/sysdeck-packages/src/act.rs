//! What can be asked to change: packages, or a repository.

use rust_i18n::t;
use sysdeck_packagekit::{Change, PackageId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Packages(Change),
    Enable {
        repo: String,
        enabled: bool,
    },
    /// Removing a repository may take packages with it, which the simulation shows first.
    RemoveRepo(String),
}

impl Act {
    /// Whether it can be simulated: enabling or disabling a repository changes no package.
    pub fn simulated(&self) -> bool {
        !matches!(self, Self::Enable { .. })
    }

    pub fn is_about_repos(&self) -> bool {
        !matches!(self, Self::Packages(_))
    }

    /// The title of the box that asks, and the question in it.
    pub fn question(&self) -> (String, String) {
        let (name, version) = self.named();
        let (title, question) = match self {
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
            Self::Enable { enabled: true, .. } => {
                (t!("enable_title"), t!("enable_question", name = name))
            }
            Self::Enable { enabled: false, .. } => {
                (t!("disable_title"), t!("disable_question", name = name))
            }
            Self::RemoveRepo(_) => (t!("remove_title"), t!("repo_remove_question", name = name)),
        };
        (title.into_owned(), question.into_owned())
    }

    /// What is said while it is made.
    pub fn doing(&self) -> String {
        let (name, _) = self.named();
        match self {
            Self::Packages(Change::Remove(_)) | Self::RemoveRepo(_) => {
                t!("removing", name = name)
            }
            Self::Packages(Change::Replace(_)) => t!("replacing", name = name),
            Self::Packages(Change::Install(_) | Change::Update(_)) => {
                t!("installing", name = name)
            }
            Self::Enable { enabled: true, .. } => t!("enabling", name = name),
            Self::Enable { enabled: false, .. } => t!("disabling", name = name),
        }
        .into_owned()
    }

    /// What is said when it went well.
    pub fn done(&self) -> String {
        let (name, _) = self.named();
        match self {
            Self::Packages(Change::Remove(_)) | Self::RemoveRepo(_) => t!("removed", name = name),
            Self::Packages(Change::Replace(_)) => t!("replaced", name = name),
            Self::Packages(Change::Install(_) | Change::Update(_)) => {
                t!("installed_done", name = name)
            }
            Self::Enable { enabled: true, .. } => t!("enabled_done", name = name),
            Self::Enable { enabled: false, .. } => t!("disabled_done", name = name),
        }
        .into_owned()
    }

    /// The name and version it is about: the panel changes one thing at a time.
    fn named(&self) -> (&str, &str) {
        match self {
            Self::Packages(change) => change
                .ids()
                .first()
                .map_or(("", ""), |id: &PackageId| (id.name(), id.version())),
            Self::Enable { repo, .. } | Self::RemoveRepo(repo) => (repo, ""),
        }
    }
}
