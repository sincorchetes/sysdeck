//! What the panel asks of PackageKit. The panel only knows this trait, so PackageKit can be
//! replaced by a fake in the tests of the panel and of the job.

use futures_util::future::BoxFuture;
use sysdeck_packagekit::{
    Change, Collected, Daemon, Error, Exit, Info, Offline, Options, Package, PackageId, PackageKit,
    UpdateDetail, is_optimized,
};
use tokio::sync::OnceCell;
use zbus::Connection;

use crate::model::Update;

pub trait Source: Send + Sync + 'static {
    /// What the daemon is, which also says whether it is there.
    fn daemon(&self) -> BoxFuture<'_, Result<Daemon, Error>>;
    /// The updates that are available, without what each is about: asking that of all of them
    /// can take minutes (the apt backend downloads every changelog).
    fn updates(&self) -> BoxFuture<'_, Result<Vec<Update>, Error>>;
    /// What one update is about, if PackageKit says.
    fn detail(&self, id: PackageId) -> BoxFuture<'_, Result<Option<UpdateDetail>, Error>>;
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
    /// What is downloaded and waiting for the next start.
    fn offline(&self) -> BoxFuture<'_, Result<Offline, Error>>;
    /// Downloads these and has them installed at the next start. Nothing is installed now.
    fn download(
        &self,
        ids: Vec<PackageId>,
        options: Options,
    ) -> BoxFuture<'_, Result<Collected, Error>>;
    /// Takes that back.
    fn unschedule(&self) -> BoxFuture<'_, Result<(), Error>>;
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
            let packages = self.client().await?.updates().await?;
            Ok(packages.into_iter().map(Update::from).collect())
        })
    }

    fn detail(&self, id: PackageId) -> BoxFuture<'_, Result<Option<UpdateDetail>, Error>> {
        Box::pin(async move {
            let details = self.client().await?.update_details(&[id]).await?;
            Ok(details.into_iter().next())
        })
    }

    fn plan(&self, ids: Vec<PackageId>) -> BoxFuture<'_, Result<Vec<Package>, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            // PackageKit cannot simulate what it cannot install: the ids are said back.
            if ids.iter().any(is_optimized) && client.daemon().await?.whole_upgrades_only() {
                let chosen = ids.into_iter().map(|id| Package {
                    info: Info::Updating,
                    id,
                    summary: String::new(),
                });
                return Ok(chosen.collect());
            }
            client.plan(&Change::Update(ids)).await
        })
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

    fn offline(&self) -> BoxFuture<'_, Result<Offline, Error>> {
        Box::pin(async move { self.client().await?.offline().await })
    }

    fn download(
        &self,
        ids: Vec<PackageId>,
        options: Options,
    ) -> BoxFuture<'_, Result<Collected, Error>> {
        Box::pin(async move {
            let client = self.client().await?;
            let interactive = options.interactive;
            let downloaded = client.download(&ids, options).await?;
            if downloaded.exit == Exit::Success {
                client.schedule_offline(interactive).await?;
            }
            Ok(downloaded)
        })
    }

    fn unschedule(&self) -> BoxFuture<'_, Result<(), Error>> {
        Box::pin(async move { self.client().await?.cancel_offline(true).await })
    }
}

#[cfg(test)]
mod tests;
