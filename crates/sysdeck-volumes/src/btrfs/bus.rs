//! Btrfs filesystems over `org.freedesktop.UDisks2` and its Btrfs module.

use std::collections::HashMap;

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;
use zbus::{OwnedObjectPath, Variant};

use super::{
    model::{MAX_FILESYSTEMS, Snapshot, Subvolume},
    parse::{mounted, snapshot, subvolumes},
    storage::{Action, Trouble, guard},
};
use crate::{
    props::{MANAGER, valid_block_path},
    storage::Storage,
    udisks::{Conn, change},
};

const IF_MANAGER: &str = "org.freedesktop.UDisks2.Manager.BTRFS";
const IF_FS: &str = "org.freedesktop.UDisks2.Filesystem.BTRFS";

type Options<'a> = HashMap<&'a str, Variant<'a>>;
type Said = (Vec<(u64, u64, String)>, i32);

#[derive(Default)]
pub struct Bus {
    conn: Conn,
}

impl Bus {
    #[cfg(test)]
    pub fn over(connection: zbus::Connection) -> Self {
        Self {
            conn: Conn::over(connection),
        }
    }

    /// What UDisks2 describes, and the subvolumes of each filesystem that is mounted.
    async fn reading(&self) -> Result<Snapshot, Trouble> {
        let objects = self.conn.objects().await?;
        let mut subs: HashMap<String, Vec<Subvolume>> = HashMap::new();
        for block in mounted(&objects).into_iter().take(MAX_FILESYSTEMS) {
            let none = Options::new();
            let said: Result<Said, _> = self
                .conn
                .proxy(&block, IF_FS)
                .await?
                .call("GetSubvolumes", &(false, &none))
                .await;
            // A filesystem whose subvolumes cannot be read is still listed, without them.
            if let Ok((found, _)) = said {
                subs.insert(block, subvolumes(found));
            }
        }
        Ok(snapshot(&objects, &subs))
    }
}

fn require_fs(path: &str) -> Result<(), Trouble> {
    valid_block_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::other("refused an unexpected filesystem path"))
}

fn object(path: &str) -> Result<OwnedObjectPath, Trouble> {
    if !valid_block_path(path) {
        return Err(Trouble::other("refused an unexpected device path"));
    }
    OwnedObjectPath::try_from(path).map_err(|_| Trouble::other("refused an unexpected device path"))
}

impl Bus {
    async fn run(&self, action: Action) -> Result<(), Trouble> {
        let none = Options::new();
        let conn = &self.conn;
        match action {
            Action::CreateFilesystem {
                label,
                data,
                metadata,
                members,
            } => {
                let blocks = members
                    .iter()
                    .map(|m| object(&m.block))
                    .collect::<Result<Vec<_>, _>>()?;
                let body = (
                    blocks,
                    label.as_str(),
                    data.as_str(),
                    metadata.as_str(),
                    &none,
                );
                change!(
                    conn,
                    MANAGER,
                    IF_MANAGER,
                    "CreateVolume",
                    &body,
                    OwnedObjectPath
                )
            }
            Action::AddDevice { fs, member, .. } => {
                require_fs(&fs)?;
                let device = object(&member.block)?;
                change!(conn, &fs, IF_FS, "AddDevice", &(device, &none))
            }
            Action::RemoveDevice { fs, block, .. } => {
                require_fs(&fs)?;
                let device = object(&block)?;
                change!(conn, &fs, IF_FS, "RemoveDevice", &(device, &none))
            }
            Action::CreateSubvolume { fs, name, .. } => {
                require_fs(&fs)?;
                change!(conn, &fs, IF_FS, "CreateSubvolume", &(name.as_str(), &none))
            }
            Action::Snapshot {
                fs,
                source,
                dest,
                read_only,
                ..
            } => {
                require_fs(&fs)?;
                let body = (source.path.as_str(), dest.as_str(), read_only, &none);
                change!(conn, &fs, IF_FS, "CreateSnapshot", &body)
            }
            Action::RemoveSubvolume { fs, subvolume, .. } => {
                require_fs(&fs)?;
                change!(
                    conn,
                    &fs,
                    IF_FS,
                    "RemoveSubvolume",
                    &(subvolume.path.as_str(), &none)
                )
            }
            Action::SetLabel { fs, label, .. } => {
                require_fs(&fs)?;
                change!(conn, &fs, IF_FS, "SetLabel", &(label.as_str(), &none))
            }
        }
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
            if guard::needs_fresh(&action) {
                let fresh = self.reading().await?;
                guard::verify(&fresh, &action)?;
            }
            self.run(action).await
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(self.conn.watch(events))
    }
}

#[cfg(test)]
mod tests;
