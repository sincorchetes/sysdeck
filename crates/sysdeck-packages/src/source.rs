//! What the panel asks of PackageKit. The panel only knows this trait, so PackageKit can be
//! replaced by a fake in the tests of the panel and of the job.

use futures_util::future::BoxFuture;
use sysdeck_packagekit::{
    Collected, Daemon, Details, Error, Options, Package, PackageId, PackageKit, Repo, Search,
};
use tokio::sync::OnceCell;
use zbus::Connection;

use crate::act::Act;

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
    fn repos(&self) -> BoxFuture<'_, Result<Vec<Repo>, Error>>;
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

    fn repos(&self) -> BoxFuture<'_, Result<Vec<Repo>, Error>> {
        Box::pin(async move { self.client().await?.repos().await })
    }

    fn plan(&self, act: Act) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            match act {
                Act::Packages(change) => client.plan(&change).await,
                Act::RemoveRepo(repo) => client.plan_repo_removal(&repo).await,
                Act::Enable { .. } => Ok(vec![]),
            }
        })
    }

    fn apply(&self, act: Act, options: Options) -> BoxFuture<'_, Result<Collected, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            match act {
                Act::Packages(change) => client.apply(&change, options).await,
                Act::RemoveRepo(repo) => client.remove_repo(&repo, options).await,
                Act::Enable { repo, enabled } => client.enable_repo(&repo, enabled, options).await,
            }
        })
    }
}

#[cfg(test)]
mod tests;
