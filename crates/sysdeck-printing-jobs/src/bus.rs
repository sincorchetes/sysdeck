//! The printing service, on the thread of the bus: reads the jobs, again at each signal, and asks
//! what the box asks. It is the only thing the box talks to: no IPP, no system bus. An action
//! carries the printer, the id and the uuid the user saw, and nothing refreshes the list before
//! the service says `JobsChanged`.

use sysdeck_core::{hardening::keep_memory_private, printing_service::PrintingProxy};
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

/// Serves the box until it is closed: tells it the jobs now and at each change of the service
/// (its signals, and its coming or going), and does what it asks.
pub async fn serve(
    session: &Connection,
    tell: &(dyn Fn(Event) + Sync),
    wanted: &mut UnboundedReceiver<Act>,
) {
    let Ok(printing) = PrintingProxy::new(session).await else {
        tell(Event::Missing);
        return wait_for_quit(wanted).await;
    };
    // The service tells its callers by their executable, which nobody can read once the memory is
    // private: it is told first, with a call that carries nothing, and only then is the memory
    // made private, before any title of a job comes.
    let _ = printing.status().await;
    keep_memory_private("sysdeck-printing-jobs");
    let (Ok(bus), Ok(mut jobs), Ok(mut printers)) = (
        DBusProxy::new(session).await,
        printing.receive_jobs_changed().await,
        printing.receive_printers_changed().await,
    ) else {
        tell(Event::Missing);
        return wait_for_quit(wanted).await;
    };
    let Ok(mut owners) = bus.receive_name_owner_changed().await else {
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
