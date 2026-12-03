//! What the panel asks of PackageKit. The panel only knows this trait, so PackageKit can be
//! replaced by a fake in the tests of the panel and of the job.

use futures_util::future::BoxFuture;
use sysdeck_packagekit::{
    Change, Collected, Daemon, Error, Options, Package, PackageId, PackageKit,
};
use tokio::sync::OnceCell;
use zbus::Connection;

use crate::model::Update;

/// Most updates asked about in one request: PackageKit's own bound for a list of packages.
const MOST_DETAILS: usize = 500;

pub trait Source: Send + Sync + 'static {
    /// What the daemon is, which also says whether it is there.
    fn daemon(&self) -> BoxFuture<'_, Result<Daemon, Error>>;
    /// The updates that are available, each with what it is about where PackageKit says.
    fn updates(&self) -> BoxFuture<'_, Result<Vec<Update>, Error>>;
    /// What updating these would do, without doing it. It needs no password.
    fn plan(&self, ids: Vec<PackageId>) -> BoxFuture<'_, Result<Vec<Package>, Error>>;
    /// Updates these. `options` carries where to tell what happens and the way to cancel.
    fn apply(
        &self,
        ids: Vec<PackageId>,
        options: Options,
    ) -> BoxFuture<'_, Result<Collected, Error>>;
    /// Asks the package manager to read its repositories again.
    fn refresh(&self, options: Options) -> BoxFuture<'_, Result<Collected, Error>>;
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

    fn updates(&self) -> BoxFuture<'_, Result<Vec<Update>, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            let packages = client.updates().await?;
            let ids: Vec<PackageId> = packages
                .iter()
                .take(MOST_DETAILS)
                .map(|p| p.id.clone())
                .collect();
            // What each update is about is a bonus: without it the list is still the list.
            let mut details = match ids.is_empty() {
                true => vec![],
                false => client.update_details(&ids).await.unwrap_or_default(),
            };
            Ok(packages
                .into_iter()
                .map(|package| {
                    let at = details
                        .iter()
                        .position(|d| d.id.as_ref() == Some(&package.id));
                    Update {
                        detail: at.map(|at| details.swap_remove(at)),
                        package,
                    }
                })
                .collect())
        })
    }

    fn plan(&self, ids: Vec<PackageId>) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        Box::pin(async move { self.client().await?.plan(&Change::Update(ids)).await })
    }

    fn apply(
        &self,
        ids: Vec<PackageId>,
        options: Options,
    ) -> BoxFuture<'_, Result<Collected, Error>> {
        Box::pin(async move {
            self.client()
                .await?
                .apply(&Change::Update(ids), options)
                .await
        })
    }

    fn refresh(&self, options: Options) -> BoxFuture<'_, Result<Collected, Error>> {
        Box::pin(async move { self.client().await?.refresh(options).await })
    }
}

#[cfg(test)]
mod tests;
