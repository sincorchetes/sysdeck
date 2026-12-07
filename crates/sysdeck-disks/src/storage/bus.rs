//! D-Bus client for `org.freedesktop.UDisks2` (system bus).
//!
//! UDisks2 runs as a system service and enforces polkit itself (`org.freedesktop.udisks2.*`).
//! Methods that change something set `ALLOW_INTERACTIVE_AUTH` because `act` is only called from a
//! deliberate user key press. Every target object path is checked against `/org/freedesktop/UDisks2/`
//! and destructive actions are re-verified against a fresh `GetManagedObjects` snapshot first.

use std::{num::NonZeroUsize, time::Duration};

use futures_util::{StreamExt, future::BoxFuture};
use tokio::sync::{OnceCell, mpsc};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, Proxy, message::Type, proxy::MethodFlags,
};

use super::{
    Action, Storage, Trouble,
    guard::{needs_fresh_guard, verify_fresh},
    helpers::{Options, format_options, require_block, require_drive, trouble},
    parse::{Objects, snapshot},
};
use crate::{
    model::{Snapshot, Space, clean},
    space::read_space,
};

pub(super) const SERVICE: &str = "org.freedesktop.UDisks2";
pub(super) const ROOT: &str = "/org/freedesktop/UDisks2";
const OBJ_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const IF_DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const IF_ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
const IF_BLOCK: &str = "org.freedesktop.UDisks2.Block";
const IF_TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const IF_PART: &str = "org.freedesktop.UDisks2.Partition";
const IF_FS: &str = "org.freedesktop.UDisks2.Filesystem";
const IF_SWAP: &str = "org.freedesktop.UDisks2.Swapspace";
const IF_ENC: &str = "org.freedesktop.UDisks2.Encrypted";

const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

type SpaceReader = fn(&str) -> Option<Space>;

pub struct Bus {
    connection: OnceCell<Connection>,
    space_reader: SpaceReader,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            connection: OnceCell::new(),
            space_reader: read_space,
        }
    }
}

impl Bus {
    #[cfg(test)]
    pub fn over(connection: Connection, space_reader: SpaceReader) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self {
            connection: cell,
            space_reader,
        }
    }

    async fn connect(&self) -> Result<&Connection, Trouble> {
        self.connection
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))
    }

    async fn proxy<'a>(
        &'a self,
        path: &'a str,
        interface: &'static str,
    ) -> Result<Proxy<'a>, Trouble> {
        let conn = self.connect().await?;
        Proxy::new(conn, SERVICE, path, interface)
            .await
            .map_err(trouble)
    }

    async fn read_objects(&self) -> Result<Snapshot, Trouble> {
        let manager = self.proxy(ROOT, OBJ_MANAGER).await?;
        let objects: Objects = manager
            .call("GetManagedObjects", &())
            .await
            .map_err(trouble)?;
        Ok(snapshot(&objects))
    }
}

macro_rules! udisks_call {
    ($bus:expr, $path:expr, $iface:expr, $method:expr, $ret:ty, $body:expr) => {
        $bus.proxy($path, $iface)
            .await?
            .call_with_flags::<_, _, $ret>($method, MethodFlags::ALLOW_INTERACTIVE_AUTH, $body)
            .await
            .map(|_| ())
            .map_err(trouble)
    };
}

impl Storage for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move {
            let mut snap = self.read_objects().await?;
            let reader = self.space_reader;
            let mounts: Vec<(usize, String)> = snap
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, b)| Some((i, b.mounts.first()?.clone())))
                .collect();
            if !mounts.is_empty() {
                let spaces = tokio::task::spawn_blocking(move || {
                    mounts
                        .into_iter()
                        .map(|(i, m)| (i, reader(&m)))
                        .collect::<Vec<_>>()
                })
                .await
                .map_err(|e| Trouble::Other(clean(&e.to_string())))?;
                for (i, sp) in spaces {
                    if let Some(block) = snap.blocks.get_mut(i) {
                        block.space = sp;
                    }
                }
            }
            Ok(snap)
        })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            if needs_fresh_guard(&action) {
                let fresh = self.read_objects().await?;
                verify_fresh(&fresh, &action)?;
            }
            let empty = Options::new();
            match action {
                Action::Mount { block } => {
                    require_block(&block)?;
                    udisks_call!(self, &block, IF_FS, "Mount", String, &(&empty,))
                }
                Action::Unmount { block } => {
                    require_block(&block)?;
                    udisks_call!(self, &block, IF_FS, "Unmount", (), &(&empty,))
                }
                Action::SwapStart { block } => {
                    require_block(&block)?;
                    udisks_call!(self, &block, IF_SWAP, "Start", (), &(&empty,))
                }
                Action::SwapStop { block } => {
                    require_block(&block)?;
                    udisks_call!(self, &block, IF_SWAP, "Stop", (), &(&empty,))
                }
                Action::Unlock { block, passphrase } => {
                    require_block(&block)?;
                    udisks_call!(
                        self,
                        &block,
                        IF_ENC,
                        "Unlock",
                        OwnedObjectPath,
                        &(passphrase.as_str(), &empty)
                    )
                }
                Action::Lock { block } => {
                    require_block(&block)?;
                    udisks_call!(self, &block, IF_ENC, "Lock", (), &(&empty,))
                }
                Action::PowerOff { drive } => {
                    require_drive(&drive)?;
                    udisks_call!(self, &drive, IF_DRIVE, "PowerOff", (), &(&empty,))
                }
                Action::SmartRefresh { drive } => {
                    require_drive(&drive)?;
                    udisks_call!(self, &drive, IF_ATA, "SmartUpdate", (), &(&empty,))
                }
                Action::CreateTable { disk, kind, .. } => {
                    require_block(&disk)?;
                    udisks_call!(
                        self,
                        &disk,
                        IF_BLOCK,
                        "Format",
                        (),
                        &(kind.udisks_name(), &empty)
                    )
                }
                Action::Format {
                    block,
                    fs,
                    label,
                    passphrase,
                    ..
                } => {
                    require_block(&block)?;
                    let opts = format_options(fs, &label, passphrase.as_deref());
                    udisks_call!(
                        self,
                        &block,
                        IF_BLOCK,
                        "Format",
                        (),
                        &(fs.udisks_name(), &opts)
                    )
                }
                Action::CreatePartition {
                    disk,
                    offset,
                    size,
                    fs,
                    label,
                    passphrase,
                } => {
                    require_block(&disk)?;
                    let fmt_opts = format_options(fs, &label, passphrase.as_deref());
                    udisks_call!(
                        self,
                        &disk,
                        IF_TABLE,
                        "CreatePartitionAndFormat",
                        OwnedObjectPath,
                        &(
                            offset,
                            size,
                            "",
                            label.as_str(),
                            &empty,
                            fs.udisks_name(),
                            &fmt_opts,
                        )
                    )
                }
                Action::DeletePartition { partition, .. } => {
                    require_block(&partition)?;
                    udisks_call!(self, &partition, IF_PART, "Delete", (), &(&empty,))
                }
                Action::ResizePartition {
                    partition,
                    current_size,
                    new_size,
                    has_filesystem,
                    ..
                } => {
                    require_block(&partition)?;
                    if new_size < current_size {
                        if has_filesystem {
                            udisks_call!(
                                self,
                                &partition,
                                IF_FS,
                                "Resize",
                                (),
                                &(new_size, &empty)
                            )?;
                        }
                        udisks_call!(self, &partition, IF_PART, "Resize", (), &(new_size, &empty))
                    } else {
                        udisks_call!(self, &partition, IF_PART, "Resize", (), &(new_size, &empty))?;
                        if has_filesystem {
                            udisks_call!(self, &partition, IF_FS, "Resize", (), &(0_u64, &empty))?;
                        }
                        Ok(())
                    }
                }
            }
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let conn = self.connect().await?;
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(SERVICE)
                .path_namespace(ROOT)
                .build()
                .map_err(trouble)?;
            let mut stream = MessageStream::for_match_rule(rule, conn, Some(QUEUED_SIGNALS))
                .await
                .map_err(trouble)?;
            while !events.is_closed() {
                match tokio::time::timeout(Duration::from_secs(3), stream.next()).await {
                    Ok(Some(_)) => {
                        let _ = events.try_send(());
                    }
                    Ok(None) => return Err(Trouble::Other("the bus closed the connection".into())),
                    Err(_) => {}
                }
            }
            Ok(())
        })
    }
}
