//! The backups indicator: how `sysdeck-backup-watch` says the system backups stand, which is a
//! summary of numbers and **no name** (`sysdeck_core::backups::summary`). The icon is there only
//! when something is backed up (the service of the system says there is a source), and is left out
//! while the service of the session is not running: the bar never asks the service of the system and
//! never starts anything. It is told by the signal `Changed` of the service and by it coming or
//! going. The bar is one of the programs that may ask it (`sysdeck-owners`).

use futures_lite::{
    StreamExt,
    future::{block_on, race},
};
use sysdeck_core::{
    backup_watch::{BackupWatchProxy, NAME, Status},
    backups::summary::{Health, Maintenance, Summary},
};
use tokio::sync::mpsc;
use zbus::{Connection, fdo::DBusProxy, names::BusName};

use crate::{
    state::{Backups, State},
    watcher::Server,
};

/// What the bar shows for what the service says: the worst first (a source that fails, the data found bad
/// by the maintenance, late, a disk away, a maintenance that was cut, one that stopped, a run that goes, fine). Nothing when nothing is backed
/// up, when the service said what it would never say, or when there is no service.
pub fn state_of(status: Option<Status>) -> Option<State> {
    let (reachable, wire) = status?;
    let summary = Summary::from_wire(wire).ok()?;
    if summary.health == Health::None {
        return None;
    }
    let shown = if !reachable {
        Backups::Unknown
    } else if summary.health == Health::Error {
        // A source that fails is shown first, with its number; what only the maintenance says (the data
        // found bad by a check or a restore test) is shown as that, and the notice tells it too.
        if summary.failing == 0 && summary.maintenance == Maintenance::Failed {
            Backups::Integrity
        } else {
            Backups::Failing(summary.failing)
        }
    } else if summary.late > 0 {
        Backups::Late(summary.late)
    } else if summary.offline > 0 {
        Backups::Away(summary.offline)
    } else if summary.maintenance == Maintenance::Interrupted {
        Backups::Interrupted
    } else if summary.maintenance == Maintenance::Stale {
        Backups::Stale
    } else if summary.health == Health::Warn {
        Backups::Away(summary.offline)
    } else if summary.running {
        Backups::Running
    } else {
        Backups::Fine(summary.oldest_good_seconds)
    };
    Some(State::Backups(shown))
}

/// The state on `connection`.
pub async fn read_on(connection: &Connection) -> Option<State> {
    let bus = DBusProxy::new(connection).await.ok()?;
    let name = BusName::try_from(NAME).ok()?;
    if !bus.name_has_owner(name).await.unwrap_or(false) {
        return None;
    }
    let status = BackupWatchProxy::new(connection)
        .await
        .ok()?
        .status()
        .await
        .ok();
    state_of(status)
}

fn read() -> Option<State> {
    block_on(async {
        let connection = Connection::session().await.ok()?;
        read_on(&connection).await
    })
}

/// Tells each change: the service coming or going, and its signal `Changed`, which carries nothing
/// and is one reading. It ends when nobody listens, at the next change.
pub async fn follow_on(connection: &Connection, events: &mpsc::Sender<()>) {
    let (Ok(bus), Ok(watch)) = (
        DBusProxy::new(connection).await,
        BackupWatchProxy::new(connection).await,
    ) else {
        return;
    };
    let (Ok(mut owners), Ok(mut changes)) = (
        bus.receive_name_owner_changed().await,
        watch.receive_changed().await,
    ) else {
        return;
    };
    loop {
        let ours = race(
            async {
                let signal = owners.next().await?;
                Some(signal.args().is_ok_and(|args| args.name == NAME))
            },
            async { changes.next().await.map(|_| true) },
        )
        .await;
        match ours {
            None => return,
            Some(false) => {}
            Some(true) => {
                // A full queue already has a reading coming.
                let _ = events.try_send(());
                if events.is_closed() {
                    return;
                }
            }
        }
    }
}

fn follow(events: &mpsc::Sender<()>) {
    block_on(async {
        match Connection::session().await {
            Ok(connection) => follow_on(&connection, events).await,
            Err(error) => {
                eprintln!("sysdeck-indicators: no session bus for the backups: {error}")
            }
        }
    });
}

/// The backups service of the session.
pub const SESSION_BUS: Server = Server { read, follow };

#[cfg(test)]
mod tests;
