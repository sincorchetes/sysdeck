//! The printing service, on the thread of the bus: comes in at its door, reads the jobs, again at
//! each signal, which is heard on the session bus, and asks what the box asks. It is the only
//! thing the box talks to: no IPP, no system bus. An action carries the printer, the id and the
//! uuid the user saw, and nothing refreshes the list before the service says `JobsChanged`.

use std::path::{Path, PathBuf};

use sysdeck_core::{
    hardening::keep_memory_private,
    printing_service::{self, PrintingProxy},
};
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::{Connection, fdo::DBusProxy};

use crate::{
    row::{Action, arranged},
    window::{Act, Answer, Event, Pin},
};

/// Whether the error says that the service is not there, as opposed to refusing something.
fn is_missing(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::InputOutput(_) | zbus::Error::Address(_))
        || matches!(
            error,
            zbus::Error::FDO(fdo) if matches!(
                **fdo,
                zbus::fdo::Error::ServiceUnknown(_)
                    | zbus::fdo::Error::NameHasNoOwner(_)
                    | zbus::fdo::Error::NoReply(_)
            )
        )
}

/// What the service says now: the jobs, or why there are none to show.
pub async fn read(printing: &PrintingProxy<'_>) -> Event {
    let status = match printing.status().await {
        Ok(status) => status,
        Err(error) if is_missing(&error) => return Event::Missing,
        Err(_) => return Event::CupsDown,
    };
    if !status.0 {
        return Event::CupsDown;
    }
    match printing.list_jobs().await {
        Ok(rows) => Event::Jobs(arranged(rows)),
        Err(error) if is_missing(&error) => Event::Missing,
        Err(_) => Event::CupsDown,
    }
}

/// How the service answered `action` on the job `pin`.
pub async fn act(printing: &PrintingProxy<'_>, action: Action, pin: &Pin) -> Answer {
    let (printer, id, uuid) = (pin.printer.as_str(), pin.id, pin.uuid.as_str());
    let done = match action {
        Action::Cancel => printing.cancel(printer, id, uuid).await,
        Action::Hold => printing.hold(printer, id, uuid).await,
        Action::Release => printing.release(printer, id, uuid).await,
        Action::Retry => printing.retry(printer, id, uuid).await,
    };
    match done {
        Ok(()) => Answer::Done(action),
        Err(zbus::Error::MethodError(name, ..))
            if matches!(
                name.as_str(),
                "org.sysdeck.Printing1.Error.Missing" | "org.sysdeck.Printing1.Error.Changed"
            ) =>
        {
            Answer::Changed
        }
        Err(error) if is_missing(&error) => Answer::Missing,
        Err(_) => Answer::Failed,
    }
}

/// Comes in at the door of the service of `session`, under `runtime`, making the memory of the
/// box private between the two looks of the door, before any title of a job comes.
pub async fn come_in(session: &Connection, runtime: &Path) -> zbus::Result<Connection> {
    printing_service::connection(session, runtime, || {
        keep_memory_private("sysdeck-printing-jobs")
    })
    .await
}

/// Serves the box until it is closed, with what it came in with at the door of the service of
/// `session`, under `runtime`; without it, the box says the service is missing.
pub async fn open(
    session: &Connection,
    runtime: Option<PathBuf>,
    tell: &(dyn Fn(Event) + Sync),
    wanted: &mut UnboundedReceiver<Act>,
) {
    let came_in = match runtime {
        Some(runtime) => come_in(session, &runtime).await,
        None => Err(zbus::Error::Failure("no runtime folder".into())),
    };
    match came_in {
        Ok(service) => serve(session, &service, tell, wanted).await,
        Err(_) => {
            tell(Event::Missing);
            wait_for_quit(wanted).await;
        }
    }
}

/// Serves the box until it is closed: tells it the jobs now and at each change of the service
/// (its signals and its coming or going, heard on `session`), and does what it asks, on `service`,
/// the connection it came in with.
pub async fn serve(
    session: &Connection,
    service: &Connection,
    tell: &(dyn Fn(Event) + Sync),
    wanted: &mut UnboundedReceiver<Act>,
) {
    let (Ok(printing), Ok(heard), Ok(bus)) = (
        PrintingProxy::new(service).await,
        PrintingProxy::new(session).await,
        DBusProxy::new(session).await,
    ) else {
        tell(Event::Missing);
        return wait_for_quit(wanted).await;
    };
    let (Ok(mut jobs), Ok(mut printers), Ok(mut owners)) = (
        heard.receive_jobs_changed().await,
        heard.receive_printers_changed().await,
        bus.receive_name_owner_changed().await,
    ) else {
        tell(Event::Missing);
        return wait_for_quit(wanted).await;
    };
    tell(read(&printing).await);
    loop {
        tokio::select! {
            _ = futures_util::StreamExt::next(&mut jobs) => {}
            _ = futures_util::StreamExt::next(&mut printers) => {}
            _ = futures_util::StreamExt::next(&mut owners) => {}
            asked = wanted.recv() => {
                match asked {
                    None | Some(Act::Quit) => return,
                    Some(Act::Do(action, pin)) => {
                        let answer = act(&printing, action, &pin).await;
                        tell(Event::Answered(answer));
                    }
                }
                continue;
            }
        }
        tell(read(&printing).await);
    }
}

/// With nothing to read from, the reason stays on the screen until the user closes it.
async fn wait_for_quit(wanted: &mut UnboundedReceiver<Act>) {
    while let Some(act) = wanted.recv().await {
        if act == Act::Quit {
            break;
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod door_tests;
