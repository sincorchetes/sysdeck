//! ZFS over `org.sysdeck.Zfs1`, and the disks over UDisks2 (to offer the free ones).

use std::sync::atomic::{AtomicBool, Ordering};

use futures_util::future::BoxFuture;
use sysdeck_core::{daemon::run_zfs, zfs::Request};
use tokio::sync::mpsc;

use super::model::{Action, Snapshot};
use crate::{
    blocks::Blocks,
    storage::{Storage, Trouble},
    udisks::{Conn, trouble},
};

pub struct Bus {
    conn: Conn,
    /// The first reading may ask for the password; the ones after it every few seconds do not.
    first: AtomicBool,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            conn: Conn::default(),
            first: AtomicBool::new(true),
        }
    }
}

impl Bus {
    #[cfg(test)]
    pub fn over(connection: zbus::Connection) -> Self {
        Self {
            conn: Conn::over(connection),
            first: AtomicBool::new(true),
        }
    }

    async fn ask(
        &self,
        request: &Request,
        interactive: bool,
    ) -> Result<sysdeck_core::zfs::listing::Listing, Trouble> {
        let conn = self.conn.connect().await?;
        run_zfs(conn, request, interactive).await.map_err(trouble)
    }

    async fn reading(&self) -> Result<Snapshot, Trouble> {
        let interactive = self.first.swap(false, Ordering::Relaxed);
        let listing = self.ask(&Request::List, interactive).await?;
        // Without UDisks2 ZFS is still listed; there are only no disks to offer.
        let blocks = self
            .conn
            .objects()
            .await
            .map(|o| Blocks::of(&o))
            .unwrap_or_default();
        Ok(Snapshot { listing, blocks })
    }
}

impl Storage for Bus {
    type Snapshot = Snapshot;
    type Action = Action;

    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(self.reading())
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let request = match &action {
                Action::Refresh => Request::List,
                Action::Run(request) => request.clone(),
            };
            self.ask(&request, true).await.map(|_| ())
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(self.conn.watch(events))
    }

    fn working(&self, snapshot: &Snapshot) -> bool {
        snapshot.is_scrubbing()
    }
}

#[cfg(test)]
mod tests;
