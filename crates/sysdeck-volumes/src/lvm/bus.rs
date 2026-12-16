//! Volume groups and logical volumes over `org.freedesktop.UDisks2` and its LVM2 module.

use std::collections::HashMap;

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;
use zbus::{OwnedObjectPath, Variant};

use super::{
    model::Snapshot,
    parse::{is_group_path, is_volume_path, snapshot},
    storage::{Action, Trouble, guard},
};
use crate::{
    props::{MANAGER, valid_block_path},
    storage::Storage,
    udisks::{Conn, change},
};

const IF_MANAGER: &str = "org.freedesktop.UDisks2.Manager.LVM2";
const IF_GROUP: &str = "org.freedesktop.UDisks2.VolumeGroup";
const IF_VOLUME: &str = "org.freedesktop.UDisks2.LogicalVolume";
const IF_FS: &str = "org.freedesktop.UDisks2.Filesystem";

type Options<'a> = HashMap<&'a str, Variant<'a>>;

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
}

fn require_group(path: &str) -> Result<(), Trouble> {
    is_group_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::other("refused an unexpected volume group path"))
}

fn require_volume(path: &str) -> Result<(), Trouble> {
    is_volume_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::other("refused an unexpected volume path"))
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
            Action::CreateGroup { name, members } => {
                let blocks = members
                    .iter()
                    .map(|m| object(&m.block))
                    .collect::<Result<Vec<_>, _>>()?;
                let body = (name.as_str(), blocks, &none);
                change!(
                    conn,
                    MANAGER,
                    IF_MANAGER,
                    "VolumeGroupCreate",
                    &body,
                    OwnedObjectPath
                )
            }
            Action::DeleteGroup { group, .. } => {
                require_group(&group)?;
                change!(conn, &group, IF_GROUP, "Delete", &(true, &none))
            }
            Action::AddDevice { group, member } => {
                require_group(&group)?;
                let block = object(&member.block)?;
                change!(conn, &group, IF_GROUP, "AddDevice", &(block, &none))
            }
            Action::RemoveDevice { group, block } => {
                require_group(&group)?;
                let block = object(&block)?;
                change!(
                    conn,
                    &group,
                    IF_GROUP,
                    "RemoveDevice",
                    &(block, true, &none)
                )
            }
            Action::EmptyDevice { group, block } => {
                require_group(&group)?;
                let block = object(&block)?;
                change!(conn, &group, IF_GROUP, "EmptyDevice", &(block, &none))
            }
            Action::CreateVolume { group, name, size } => {
                require_group(&group)?;
                let body = (name.as_str(), size, &none);
                change!(
                    conn,
                    &group,
                    IF_GROUP,
                    "CreatePlainVolume",
                    &body,
                    OwnedObjectPath
                )
            }
            Action::DeleteVolume { volume, .. } => {
                require_volume(&volume)?;
                change!(conn, &volume, IF_VOLUME, "Delete", &(&none,))
            }
            Action::GrowVolume {
                volume,
                new_size,
                filesystem,
                ..
            } => {
                require_volume(&volume)?;
                let filesystem = filesystem.as_deref().map(object).transpose()?;
                let pvs: Vec<OwnedObjectPath> = Vec::new();
                change!(conn, &volume, IF_VOLUME, "Resize", &(new_size, pvs, &none))?;
                match filesystem {
                    Some(block) => change!(conn, block.as_str(), IF_FS, "Resize", &(0_u64, &none)),
                    None => Ok(()),
                }
            }
            Action::Activate { volume } => {
                require_volume(&volume)?;
                change!(
                    conn,
                    &volume,
                    IF_VOLUME,
                    "Activate",
                    &(&none,),
                    OwnedObjectPath
                )
            }
            Action::Deactivate { volume } => {
                require_volume(&volume)?;
                change!(conn, &volume, IF_VOLUME, "Deactivate", &(&none,))
            }
            Action::Snapshot { volume, name, size } => {
                require_volume(&volume)?;
                let body = (name.as_str(), size, &none);
                change!(
                    conn,
                    &volume,
                    IF_VOLUME,
                    "CreateSnapshot",
                    &body,
                    OwnedObjectPath
                )
            }
        }
    }
}

impl Storage for Bus {
    type Snapshot = Snapshot;
    type Action = Action;

    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move { Ok(snapshot(&self.conn.objects().await?)) })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            if guard::needs_fresh(&action) {
                let fresh = snapshot(&self.conn.objects().await?);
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
