//! The printing indicator: what `sysdeck-printingd` says at its door is going on with the
//! printers of the user, and its changes heard on the session bus. The icon is there only when
//! there is something to see (a job failed in the last day, a printer needs attention, something
//! is printing or waiting), and is left out while all is quiet, while CUPS does not answer and
//! while the service is not running: the bar never reads cupsd, and says nothing of a service that
//! is not there. It does not start it. The bar is one of the programs that may come in at the door
//! (`sysdeck-owners`).

use std::path::Path;

use futures_lite::{
    StreamExt,
    future::{block_on, race},
};
use sysdeck_core::printing_service::{self, NAME, PrintingProxy, Status, runtime};
use tokio::sync::mpsc;
use zbus::{Connection, fdo::DBusProxy, names::BusName};

use crate::{
    state::{Printing, State},
    watcher::Server,
};

/// What the bar shows for what the service says: the worst first. Nothing when CUPS does not
/// answer or when there is nothing going on.
pub fn state_of(status: Option<Status>) -> Option<State> {
    let (reachable, _printers, queued, printing, failed, attention) = status?;
    if !reachable {
        return None;
    }
    let shown = if failed > 0 {
        Printing::Failed(failed)
    } else if attention {
        Printing::Attention
    } else if printing > 0 {
        Printing::Printing(printing)
    } else if queued > 0 {
        Printing::Queued(queued)
    } else {
        return None;
    };
    Some(State::Printing(shown))
}

/// The state of the service of `session`, whose door is under `runtime`: none if it is not running
/// (it is not started for the bar), else what it says at its door, which the bar comes in at as
/// it is.
pub async fn read_on(session: &Connection, runtime: &Path) -> Option<State> {
    let bus = DBusProxy::new(session).await.ok()?;
    let name = BusName::try_from(NAME).ok()?;
    if !bus.name_has_owner(name).await.unwrap_or(false) {
        return None;
    }
    let service = printing_service::connection(session, runtime, || {})
        .await
        .ok()?;
    let status = PrintingProxy::new(&service).await.ok()?.status().await.ok();
    state_of(status)
}

fn read() -> Option<State> {
    block_on(async {
        let session = Connection::session().await.ok()?;
        read_on(&session, &runtime()?).await
    })
}

/// Tells each change: the service coming or going, and its two signals (`JobsChanged` and
/// `PrintersChanged`, which carry nothing: each is one reading). It ends when nobody listens, at
/// the next change.
pub async fn follow_on(connection: &Connection, events: &mpsc::Sender<()>) {
    let (Ok(bus), Ok(printing)) = (
        DBusProxy::new(connection).await,
        PrintingProxy::new(connection).await,
    ) else {
        return;
    };
    let (Ok(mut owners), Ok(mut jobs), Ok(mut printers)) = (
        bus.receive_name_owner_changed().await,
        printing.receive_jobs_changed().await,
        printing.receive_printers_changed().await,
    ) else {
        return;
    };
    loop {
        let ours = race(
            race(
                async {
                    let signal = owners.next().await?;
                    Some(signal.args().is_ok_and(|args| args.name == NAME))
                },
                async { jobs.next().await.map(|_| true) },
            ),
            async { printers.next().await.map(|_| true) },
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
                eprintln!("sysdeck-indicators: no session bus for printing: {error}")
            }
        }
    });
}

/// The printing service of the session.
pub const SESSION_BUS: Server = Server { read, follow };

#[cfg(test)]
mod tests;
