//! The RAID arrays over `org.freedesktop.UDisks2`.

use std::collections::HashMap;

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;
use zbus::{OwnedObjectPath, Variant};

use super::{
    model::Snapshot,
    parse::{is_array_path, snapshot},
    storage::{Action, Trouble, guard},
};
use crate::{
    props::{MANAGER, valid_block_path},
    storage::Storage,
    udisks::{Conn, change},
};

const IF_RAID: &str = "org.freedesktop.UDisks2.MDRaid";
const IF_MANAGER: &str = "org.freedesktop.UDisks2.Manager";

/// Longest name given to an array.
pub const MAX_NAME: usize = 32;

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

/// Whether `name` can name an array: letters, digits, `.`, `-` and `_`.
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn require_array(path: &str) -> Result<(), Trouble> {
    is_array_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::other("refused an unexpected array path"))
}

fn require_block(path: &str) -> Result<(), Trouble> {
    valid_block_path(path)
        .then_some(())
        .ok_or_else(|| Trouble::other("refused an unexpected device path"))
}

fn object(path: &str) -> Result<OwnedObjectPath, Trouble> {
    require_block(path)?;
    OwnedObjectPath::try_from(path).map_err(|_| Trouble::other("refused an unexpected device path"))
}

impl Bus {
    async fn run(&self, action: Action) -> Result<(), Trouble> {
        let none = Options::new();
        let conn = &self.conn;
        match action {
            Action::Start { array } => {
                require_array(&array)?;
                change!(conn, &array, IF_RAID, "Start", &(&none,))
            }
            Action::Stop { array } => {
                require_array(&array)?;
                change!(conn, &array, IF_RAID, "Stop", &(&none,))
            }
            Action::Sync { array, action } => {
                require_array(&array)?;
                change!(
                    conn,
                    &array,
                    IF_RAID,
                    "RequestSyncAction",
                    &(action.word(), &none)
                )
            }
            Action::AddMember { array, member } => {
                require_array(&array)?;
                let block = object(&member.block)?;
                change!(conn, &array, IF_RAID, "AddDevice", &(block, &none))
            }
            Action::RemoveMember { array, block } => {
                require_array(&array)?;
                let block = object(&block)?;
                change!(conn, &array, IF_RAID, "RemoveDevice", &(block, &none))
            }
            Action::Create {
                level,
                name,
                chunk_kib,
                members,
            } => {
                if !is_name(&name) {
                    return Err(Trouble::other(
                        "an array name has 1 to 32 letters, digits, . - or _",
                    ));
                }
                let blocks = members
                    .iter()
                    .map(|m| object(&m.block))
                    .collect::<Result<Vec<_>, _>>()?;
                let chunk = u64::from(chunk_kib) * 1024;
                let body = (blocks, level.as_str(), name.as_str(), chunk, &none);
                change!(
                    conn,
                    MANAGER,
                    IF_MANAGER,
                    "MDRaidCreate",
                    &body,
                    OwnedObjectPath
                )
            }
            Action::Delete { array, .. } => {
                require_array(&array)?;
                change!(conn, &array, IF_RAID, "Delete", &(&none,))
            }
        }
    }
}

impl Storage for Bus {
    type Snapshot = Snapshot;
    type Action = Action;

    fn working(&self, snapshot: &Snapshot) -> bool {
        snapshot
            .arrays
            .iter()
            .any(|a| a.running && !matches!(a.sync_action.as_str(), "" | "idle"))
    }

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
