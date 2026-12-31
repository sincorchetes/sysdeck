//! Where the queue of the user comes from: `sysdeck-printingd` (`org.sysdeck.Printing1`, at its
//! door), which reads cupsd once for everything that shows it. The panel asks the service and,
//! when the service does not answer, **says so**: it does not read the queue from cupsd in its
//! place. An action names the job as the panel just read it (id, printer and uuid), and the
//! service reads it again right before acting.

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

use sysdeck_core::printing_service::{self, JobRow, PrinterDetail, PrintingProxy};
use sysdeck_ipp::{Job, JobId, JobState, Printer, PrinterName, PrinterState, SafeText, Uri};
use tokio::runtime::Handle;
use zbus::Connection;

use crate::backend::{Action, Failure, Printers};

/// The width the texts of a row are cut to here; the service cut them already.
const WIDTH: usize = 255;

pub trait Queue: Send + Sync + 'static {
    /// The jobs of the user, the newest first. `NotRunning` when the service says that CUPS is not
    /// answering, and `ServiceMissing` when the service itself is not there.
    fn jobs(&self) -> Result<Vec<Job>, Failure>;
    fn act(&self, action: Action, job: &Job) -> Result<(), Failure>;
    /// The printers and the default, as the service has them: `NotRunning` and `ServiceMissing`
    /// as for the jobs.
    fn printers(&self) -> Result<Printers, Failure>;
}

/// The service at its door, which the panel comes in at as it is (the TUI and the window do not
/// make their memory private). What it came in with is kept, and forgotten when the service is
/// gone, so that the next call comes in again. It blocks, so it is called where blocking is
/// allowed.
pub struct AtTheDoor {
    /// The session bus, which starts the service; it is connected to when it is first needed.
    session: Mutex<Option<Connection>>,
    /// The runtime folder of the user, where the door is.
    runtime: Option<PathBuf>,
    came_in: Mutex<Option<Connection>>,
}

impl AtTheDoor {
    pub fn new() -> Self {
        Self {
            session: Mutex::new(None),
            runtime: printing_service::runtime(),
            came_in: Mutex::new(None),
        }
    }

    /// The service already reached on `connection`, and no door to come in at again.
    #[cfg(test)]
    pub(crate) fn over(connection: Connection) -> Self {
        Self {
            session: Mutex::new(None),
            runtime: None,
            came_in: Mutex::new(Some(connection)),
        }
    }

    async fn connection(&self) -> Result<Connection, Failure> {
        if let Some(connection) = held(&self.came_in) {
            return Ok(connection);
        }
        let runtime = self.runtime.as_deref().ok_or(Failure::ServiceMissing)?;
        let session = match held(&self.session) {
            Some(session) => session,
            None => Connection::session()
                .await
                .map_err(|_| Failure::ServiceMissing)?,
        };
        *lock(&self.session) = Some(session.clone());
        let connection = printing_service::connection(&session, runtime, || {})
            .await
            .map_err(|_| Failure::ServiceMissing)?;
        *lock(&self.came_in) = Some(connection.clone());
        Ok(connection)
    }

    /// Does `work`; a service that is gone is forgotten.
    fn run<T>(&self, work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
        let done = Handle::try_current()
            .map_err(|_| Failure::ServiceMissing)?
            .block_on(work);
        if matches!(done, Err(Failure::ServiceMissing)) {
            *lock(&self.came_in) = None;
        }
        done
    }
}

fn lock(held: &Mutex<Option<Connection>>) -> MutexGuard<'_, Option<Connection>> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

fn held(held: &Mutex<Option<Connection>>) -> Option<Connection> {
    lock(held).clone()
}

impl Default for AtTheDoor {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue for AtTheDoor {
    fn jobs(&self) -> Result<Vec<Job>, Failure> {
        self.run(async {
            let connection = self.connection().await?;
            let proxy = PrintingProxy::new(&connection).await.map_err(failure)?;
            if !proxy.status().await.map_err(failure)?.0 {
                return Err(Failure::NotRunning);
            }
            let rows = proxy.list_jobs().await.map_err(failure)?;
            Ok(rows.iter().filter_map(job_of).collect())
        })
    }

    fn printers(&self) -> Result<Printers, Failure> {
        self.run(async {
            let connection = self.connection().await?;
            let proxy = PrintingProxy::new(&connection).await.map_err(failure)?;
            if !proxy.status().await.map_err(failure)?.0 {
                return Err(Failure::NotRunning);
            }
            let details = proxy.list_printer_details().await.map_err(failure)?;
            let default = details
                .iter()
                .find(|detail| detail.3)
                .and_then(|detail| PrinterName::new(&detail.0).ok());
            let list = details.iter().filter_map(printer_of).collect();
            Ok(Printers { list, default })
        })
    }

    fn act(&self, action: Action, job: &Job) -> Result<(), Failure> {
        // A job that cannot be named in full is one that cannot be told apart: nothing is done.
        let (Some(printer), Some(uuid)) = (&job.printer, &job.uuid) else {
            return Err(Failure::Gone);
        };
        let (printer, uuid, id) = (printer.to_string(), uuid.as_str().to_owned(), job.id.get());
        let id = u32::try_from(id).map_err(|_| Failure::Gone)?;
        self.run(async {
            let connection = self.connection().await?;
            let proxy = PrintingProxy::new(&connection).await.map_err(failure)?;
            match action {
                Action::Cancel => proxy.cancel(&printer, id, &uuid).await,
                Action::Hold => proxy.hold(&printer, id, &uuid).await,
                Action::Release => proxy.release(&printer, id, &uuid).await,
            }
            .map_err(failure)
        })
    }
}

/// What a call that did not work says, in the words of the panel.
fn failure(error: zbus::Error) -> Failure {
    match error {
        zbus::Error::MethodError(name, ..) => match name.as_str() {
            "org.sysdeck.Printing1.Error.Missing" | "org.sysdeck.Printing1.Error.Changed" => {
                Failure::Gone
            }
            _ => Failure::Other,
        },
        zbus::Error::FDO(error) => match *error {
            zbus::fdo::Error::ServiceUnknown(_)
            | zbus::fdo::Error::NameHasNoOwner(_)
            | zbus::fdo::Error::NoReply(_) => Failure::ServiceMissing,
            _ => Failure::Other,
        },
        zbus::Error::InputOutput(_) | zbus::Error::Address(_) => Failure::ServiceMissing,
        _ => Failure::Other,
    }
}

/// A row as a job; `None` for a row that is not one (an id that is not positive, a queue that has
/// no valid name).
fn job_of(row: &JobRow) -> Option<Job> {
    let (id, uuid, printer, title, state, reason, kib, created, completed) = row;
    Some(Job {
        id: JobId::new(i32::try_from(*id).ok()?).ok()?,
        printer: Some(PrinterName::new(printer).ok()?),
        name: SafeText::new(title, WIDTH),
        // The service holds the jobs of the user and nobody else's.
        owner: SafeText::new("", WIDTH),
        state: state_of(state),
        state_reasons: if reason.is_empty() {
            vec![]
        } else {
            vec![SafeText::new(reason, WIDTH)]
        },
        size_kib: i32::try_from(*kib).ok(),
        created: seconds(*created),
        completed: seconds(*completed),
        uuid: (!uuid.is_empty()).then(|| SafeText::new(uuid, WIDTH)),
        printer_state_message: SafeText::new("", WIDTH),
    })
}

/// A detail as a printer; `None` for one that is not (a name that is not a queue's). The address
/// of the device is read again as an address, which keeps no `user:password@`.
fn printer_of(detail: &PrinterDetail) -> Option<Printer> {
    let (name, state, accepting, _default, shared, device, info, location, model, uuid, changed) =
        detail;
    Some(Printer {
        name: PrinterName::new(name).ok()?,
        state: match state.as_str() {
            "idle" => PrinterState::Idle,
            "processing" => PrinterState::Processing,
            "stopped" => PrinterState::Stopped,
            _ => PrinterState::Unknown(0),
        },
        // What needs the user is the service's to say; the panel does not show reasons.
        state_reasons: vec![],
        accepting_jobs: *accepting,
        shared: *shared,
        device_uri: Uri::new(device).ok(),
        info: SafeText::new(info, WIDTH),
        location: SafeText::new(location, WIDTH),
        make_and_model: SafeText::new(model, WIDTH),
        uuid: (!uuid.is_empty()).then(|| SafeText::new(uuid, WIDTH)),
        state_change_time: (*changed != 0).then_some(*changed),
    })
}

/// A time in seconds, with 0 for "it has not happened".
fn seconds(at: u64) -> Option<i32> {
    i32::try_from(at).ok().filter(|at| *at > 0)
}

fn state_of(state: &str) -> JobState {
    match state {
        "pending" => JobState::Pending,
        "held" => JobState::Held,
        "processing" => JobState::Processing,
        "stopped" => JobState::Stopped,
        "canceled" => JobState::Canceled,
        "aborted" => JobState::Aborted,
        "completed" => JobState::Completed,
        _ => JobState::Unknown(0),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod door_tests;
