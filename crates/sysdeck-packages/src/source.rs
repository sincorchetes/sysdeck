//! What the panel asks of PackageKit. The panel only knows this trait, so PackageKit can be
//! replaced by a fake in the tests of the panel and of the job.

use futures_util::future::BoxFuture;
use rust_i18n::t;
use sysdeck_core::{
    daemon::{
        add_repository, delete_apt_source, edit_apt_source, edit_repository, remove_repository,
    },
    grant,
    repository::{
        Family, Key, apt,
        edit::{self, Changes, Section},
    },
};
use sysdeck_packagekit::{
    Change, Collected, Daemon, Details, Error, Exit, Info, Options, Package, PackageId, PackageKit,
    Repo, Restart, Search, is_optimized,
};
use tokio::sync::OnceCell;
use zbus::Connection;

use crate::{act::Act, fetch, file::still_the_same, unsigned, whole};

/// Which packages the list holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Query {
    Installed,
    /// Those whose name matches this text, installed or not.
    Search(String),
}

/// What is known of one package: what it is, and every version of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub details: Details,
    pub versions: Vec<Package>,
}

pub trait Source: Send + Sync + 'static {
    /// What the daemon is, which also says whether it is there.
    fn daemon(&self) -> BoxFuture<'_, Result<Daemon, Error>>;
    fn list(&self, query: Query) -> BoxFuture<'_, Result<Vec<Package>, Error>>;
    fn about(&self, id: PackageId) -> BoxFuture<'_, Result<About, Error>>;
    /// What a package file says it is.
    fn file(&self, path: String) -> BoxFuture<'_, Result<(Option<PackageId>, Details), Error>>;
    fn repos(&self) -> BoxFuture<'_, Result<Vec<Repo>, Error>>;
    /// apt's repositories, as its files say them.
    fn apt(&self) -> BoxFuture<'_, Vec<apt::Entry>>;
    /// The signing key at an address or in a file.
    fn key(&self, from: String) -> BoxFuture<'_, Result<Key, String>>;
    /// What the repository `id` says of what can be edited.
    fn section(&self, id: String) -> BoxFuture<'_, Result<Section, String>>;
    /// What the change would do, without doing it. It needs no password.
    fn plan(&self, act: Act) -> BoxFuture<'_, Result<Vec<Package>, Error>>;
    /// Makes the change. `options` carries where to tell what happens and the way to cancel.
    fn apply(&self, act: Act, options: Options) -> BoxFuture<'_, Result<Collected, Error>>;
}

/// PackageKit on the system bus. The connection is made the first time it is needed.
#[derive(Default)]
pub struct Live {
    client: OnceCell<PackageKit>,
}

impl Live {
    /// Over a connection that is already made, for the tests (a bus of their own).
    #[cfg(test)]
    pub fn on(connection: Connection) -> Self {
        let live = Self::default();
        let _ = live.client.set(PackageKit::new(connection));
        live
    }

    async fn client(&self) -> Result<&PackageKit, Error> {
        self.client
            .get_or_try_init(|| async { Ok(PackageKit::new(Connection::system().await?)) })
            .await
    }
}

/// What a repository says, from the one file that has it. The files are readable by all.
fn read_section(id: &str) -> Result<Section, String> {
    let folder = std::path::Path::new("/").join(Family::Dnf.folders().0);
    edit::find(&folder, id)
        .and_then(|(_, text)| edit::read(&text, id))
        .ok_or_else(|| t!("edit_not_found").into_owned())
}

/// What `sysdeck-repod` is asked.
enum Ours {
    Add(sysdeck_core::daemon::NewRepository),
    Edit(String, Changes),
    Remove(String),
    AptEdit(String, String, Changes),
    AptDelete(String, String),
}

/// What `sysdeck-repod` answered, as a sentence: that it was not given the repository files, with
/// the command that gives them, that it is not there, or its own words.
pub(crate) fn not_done(error: &zbus::Error) -> String {
    if grant::REPOSITORIES.is_refusal(error) {
        return t!("not_granted", command = grant::REPOSITORIES.command()).into_owned();
    }
    let text = error.to_string();
    if text.contains("ServiceUnknown") {
        t!("no_service").into_owned()
    } else {
        sysdeck_packagekit::clean(&text, 300, false)
    }
}

/// Asks `sysdeck-repod`. It is not a transaction of PackageKit, so there is nothing to follow:
/// it is done or it is refused.
async fn ours(what: Ours, interactive: bool) -> Result<Collected, Error> {
    let said = |e: zbus::Error| Error::Failed(not_done(&e));
    let connection = Connection::system().await.map_err(said)?;
    match what {
        Ours::Add(new) => add_repository(&connection, &new, interactive).await,
        Ours::Edit(id, changes) => edit_repository(&connection, &id, &changes, interactive).await,
        Ours::Remove(name) => remove_repository(&connection, &name, interactive).await,
        Ours::AptEdit(file, was, changes) => {
            edit_apt_source(&connection, &file, &was, &changes, interactive).await
        }
        Ours::AptDelete(file, was) => {
            delete_apt_source(&connection, &file, &was, interactive).await
        }
    }
    .map_err(said)?;
    Ok(Collected {
        packages: vec![],
        details: vec![],
        updates: vec![],
        repos: vec![],
        restart: Restart::None,
        error: None,
        exit: Exit::Success,
    })
}

/// With pacman, installing while updates are pending would be a partial upgrade.
async fn must_be_updated(client: &PackageKit, change: &Change) -> Result<(), Error> {
    let daemon = client.daemon().await?;
    if daemon.whole_upgrades_only()
        && whole::update_first(&daemon, change, &client.updates().await?)
    {
        return Err(Error::Failed(t!("update_first").into_owned()));
    }
    Ok(())
}

impl Source for Live {
    fn daemon(&self) -> BoxFuture<'_, Result<Daemon, Error>> {
        Box::pin(async move { self.client().await?.daemon().await })
    }

    fn list(&self, query: Query) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            match query {
                Query::Installed => client.installed().await,
                Query::Search(text) => client.search(&text, Search::Names).await,
            }
        })
    }

    fn about(&self, id: PackageId) -> BoxFuture<'_, Result<About, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            Ok(About {
                details: client.details(&id).await?,
                // The versions are a bonus: a backend that cannot say leaves the one opened.
                versions: client.versions(&id).await.unwrap_or_default(),
            })
        })
    }

    fn section(&self, id: String) -> BoxFuture<'_, Result<Section, String>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || read_section(&id))
                .await
                .map_err(|e| e.to_string())?
        })
    }

    fn key(&self, from: String) -> BoxFuture<'_, Result<Key, String>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || fetch::key(&from))
                .await
                .map_err(|e| e.to_string())?
        })
    }

    fn file(&self, path: String) -> BoxFuture<'_, Result<(Option<PackageId>, Details), Error>> {
        Box::pin(async move { self.client().await?.file_details(&path).await })
    }

    fn repos(&self) -> BoxFuture<'_, Result<Vec<Repo>, Error>> {
        Box::pin(async move { self.client().await?.repos().await })
    }

    fn apt(&self) -> BoxFuture<'_, Vec<apt::Entry>> {
        Box::pin(async {
            tokio::task::spawn_blocking(|| apt::scan(std::path::Path::new("/etc/apt")))
                .await
                .unwrap_or_default()
        })
    }

    fn plan(&self, act: Act) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            match act {
                Act::Packages(change) => {
                    must_be_updated(client, &change).await?;
                    // PackageKit cannot simulate what it cannot install: what was chosen is said.
                    if client.daemon().await?.whole_upgrades_only()
                        && change.ids().iter().any(is_optimized)
                    {
                        let chosen = change.ids().iter().map(|id| Package {
                            info: Info::Installing,
                            id: id.clone(),
                            summary: String::new(),
                        });
                        return Ok(chosen.collect());
                    }
                    client.plan(&change).await
                }
                Act::File(file) => {
                    must_be_updated(client, &Change::Install(vec![])).await?;
                    still_the_same(&file.path, &file.pin).await?;
                    client.plan_file(&file.path).await
                }
                Act::RemoveRepo(repo) => client.plan_repo_removal(&repo).await,
                Act::Enable { .. }
                | Act::AddRepo { .. }
                | Act::Edit { .. }
                | Act::RemoveAdded(_)
                | Act::AptEdit { .. }
                | Act::AptDelete { .. }
                | Act::AptToggle { .. }
                | Act::Refresh => Ok(vec![]),
            }
        })
    }

    fn apply(&self, act: Act, options: Options) -> BoxFuture<'_, Result<Collected, Error>> {
        Box::pin(async move {
            match act {
                Act::File(file) => {
                    let client = self.client().await?;
                    still_the_same(&file.path, &file.pin).await?;
                    let done = client
                        .install_file(&file.path, file.trusted, options)
                        .await?;
                    Ok(unsigned::marked(done, &file.path))
                }
                Act::Packages(change) => self.client().await?.apply(&change, options).await,
                Act::RemoveRepo(repo) => self.client().await?.remove_repo(&repo, options).await,
                Act::Enable { repo, enabled } => {
                    let client = self.client().await?;
                    client.enable_repo(&repo, enabled, options).await
                }
                Act::AddRepo { new, .. } => ours(Ours::Add(new), options.interactive).await,
                Act::Edit { repo, changes, .. } => {
                    ours(Ours::Edit(repo, changes), options.interactive).await
                }
                Act::RemoveAdded(name) => ours(Ours::Remove(name), options.interactive).await,
                Act::AptEdit {
                    file, was, changes, ..
                } => ours(Ours::AptEdit(file, was, changes), options.interactive).await,
                Act::AptToggle { file, was, enabled } => {
                    let said = if enabled { "yes" } else { "no" };
                    let change = Changes(vec![("Enabled".to_owned(), said.to_owned())]);
                    ours(Ours::AptEdit(file, was, change), options.interactive).await
                }
                Act::Refresh => self.client().await?.refresh(options).await,
                Act::AptDelete { file, was } => {
                    ours(Ours::AptDelete(file, was), options.interactive).await
                }
            }
        })
    }
}

#[cfg(test)]
mod tests;
