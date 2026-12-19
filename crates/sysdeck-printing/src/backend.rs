//! What the panel asks of CUPS, as a trait: the panel never holds a `Client`, so a test puts a
//! fake in its place. [`Ipp`] is the real one, over the socket of cupsd.

use std::sync::Arc;

use crate::{
    change::Change,
    helper::{Admin, AdminError, Helper, NewPrinter},
    presence::Presence,
    queue::Queue,
};
use sysdeck_ipp::{
    Client, Error, Job, JobId, JobsQuery, MimeType, Ppd, PpdQuery, Printer, PrinterName,
    codes::Status, wire::Attribute,
};

/// Why a call to CUPS did not give an answer, in the words a panel can tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The socket is missing, refuses, or cupsd is silent past the deadline.
    NotRunning,
    /// The socket is missing and there is no `cupsd` in the usual places: CUPS is not here.
    NotInstalled,
    /// cupsd says an administrator must allow it: the panel does not retry.
    NeedsAuthorization,
    /// cupsd does not know it (any more).
    Gone,
    /// `sysdeck-printingd`, which tells the panel what the queue is, does not answer on the
    /// session bus: not running, or not installed. The panel does not read the queue by itself.
    ServiceMissing,
    /// `cups-pk-helper`, which does the writes of an administrator, is not on the bus.
    HelperMissing,
    Other,
}

impl Failure {
    /// CUPS cannot be reached at all, so there is nothing else to try.
    pub fn is_unreachable(self) -> bool {
        matches!(self, Self::NotRunning | Self::NotInstalled)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::NotRunning | Error::Timeout => Self::NotRunning,
            Error::Ipp { status, .. } if status == Status::NOT_FOUND => Self::Gone,
            other if other.needs_authorization() => Self::NeedsAuthorization,
            _ => Self::Other,
        }
    }
}

/// The printers, and which of them is the default of the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printers {
    pub list: Vec<Printer>,
    pub default: Option<PrinterName>,
}

/// What the user does to one of their own jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Cancel,
    Hold,
    Release,
}

pub trait PrintBackend: Send + Sync + 'static {
    fn printers(&self) -> Result<Printers, Failure>;
    /// The jobs of the user that are not completed.
    fn jobs(&self) -> Result<Vec<Job>, Failure>;
    fn job(&self, id: JobId) -> Result<Job, Failure>;
    /// Acts on `job`, as it was read right before: its id, printer and uuid are what is changed.
    fn act(&self, action: Action, job: &Job) -> Result<(), Failure>;
    /// Whether the queue is told by a service that pushes a signal when it changes, so that the
    /// panel reads it then instead of by the clock.
    fn follows_service(&self) -> bool {
        false
    }
    /// Attributes of one printer, as it sent them (untrusted).
    fn attributes(&self, name: &PrinterName, requested: &[&str])
    -> Result<Vec<Attribute>, Failure>;
    /// Sends a PDF to a printer as a job of the user.
    fn print(&self, name: &PrinterName, pdf: &[u8], job_name: &str) -> Result<JobId, Failure>;
    /// One printer, as cupsd has it now.
    fn printer(&self, name: &PrinterName) -> Result<Printer, Failure>;
    /// How many jobs of anyone are waiting or printing on that queue.
    fn queued(&self, name: &PrinterName) -> Result<usize, Failure>;
    /// A write of an administrator, through `cups-pk-helper`.
    fn change(&self, change: Change, name: &PrinterName) -> Result<(), Failure>;
    /// A new queue, through `cups-pk-helper`.
    fn add(&self, printer: &NewPrinter) -> Result<(), Failure>;
    /// The PPDs that cupsd has installed, narrowed by the query.
    fn ppds(&self, query: &PpdQuery) -> Result<Vec<Ppd>, Failure>;
}

impl From<AdminError> for Failure {
    fn from(error: AdminError) -> Self {
        match error {
            AdminError::HelperMissing => Self::HelperMissing,
            AdminError::Denied => Self::NeedsAuthorization,
            AdminError::Failed => Self::Other,
        }
    }
}

/// Whether this is how cupsd says that no default printer is set: "not found", or an answer
/// without a printer. Any other error is a real failure.
fn no_default(error: &Error) -> bool {
    match error {
        Error::Ipp { status, .. } => *status == Status::NOT_FOUND,
        Error::Malformed(_) => true,
        _ => false,
    }
}

/// CUPS over its unix socket.
pub struct Ipp {
    client: Client,
    /// What is on disk, to tell "not installed" from "not running"; without it, never the first.
    presence: Option<Presence>,
    admin: Arc<dyn Admin>,
    /// The service that tells what the queue is; without it the queue is read from cupsd.
    queue: Option<Arc<dyn Queue>>,
}

impl Ipp {
    pub fn local() -> Self {
        Self::new(Client::local()).with_presence(Presence::standard())
    }

    pub(crate) fn new(client: Client) -> Self {
        Self {
            client,
            presence: None,
            admin: Arc::new(Helper::system()),
            queue: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_admin(mut self, admin: Arc<dyn Admin>) -> Self {
        self.admin = admin;
        self
    }

    /// The queue is told by `queue` instead of being read from cupsd.
    pub(crate) fn with_queue(mut self, queue: Arc<dyn Queue>) -> Self {
        self.queue = Some(queue);
        self
    }

    pub(crate) fn with_presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// The failure for an error: a socket that is missing, with no CUPS on the disk, is "not
    /// installed"; a silent cupsd is "not running" because its socket is there.
    pub(crate) fn failure(&self, error: Error) -> Failure {
        let absent = error == Error::NotRunning
            && self
                .presence
                .as_ref()
                .is_some_and(|found| !found.installed());
        if absent {
            Failure::NotInstalled
        } else {
            error.into()
        }
    }

    fn run<T>(&self, call: impl FnOnce(&Client) -> Result<T, Error>) -> Result<T, Failure> {
        call(&self.client).map_err(|error| self.failure(error))
    }
}

impl PrintBackend for Ipp {
    /// The printers come from the service when there is one, and only from it, as the queue does.
    fn printers(&self) -> Result<Printers, Failure> {
        if let Some(queue) = &self.queue {
            return queue.printers().map_err(|failure| match failure {
                Failure::NotRunning => self.failure(Error::NotRunning),
                other => other,
            });
        }
        let list = self.run(Client::get_printers)?;
        let default = match self.client.get_default() {
            Ok(printer) => Some(printer.name),
            Err(error) if no_default(&error) => None,
            Err(error) => return Err(self.failure(error)),
        };
        Ok(Printers { list, default })
    }

    /// The queue comes from the service when there is one, and **only** from it: if it does not
    /// answer, that is what the panel says, and cupsd is not asked in its place.
    fn jobs(&self) -> Result<Vec<Job>, Failure> {
        match &self.queue {
            Some(queue) => queue.jobs().map_err(|failure| match failure {
                Failure::NotRunning => self.failure(Error::NotRunning),
                other => other,
            }),
            None => self.run(|client| client.get_jobs(&JobsQuery::default())),
        }
    }

    fn job(&self, id: JobId) -> Result<Job, Failure> {
        match &self.queue {
            Some(_) => self
                .jobs()?
                .into_iter()
                .find(|job| job.id == id)
                .ok_or(Failure::Gone),
            None => self.run(|client| client.get_job(id)),
        }
    }

    fn act(&self, action: Action, job: &Job) -> Result<(), Failure> {
        if let Some(queue) = &self.queue {
            return queue.act(action, job);
        }
        let id = job.id;
        self.run(|client| match action {
            Action::Cancel => client.cancel_job(id),
            Action::Hold => client.hold_job(id),
            Action::Release => client.release_job(id),
        })
    }

    fn follows_service(&self) -> bool {
        self.queue.is_some()
    }

    fn attributes(
        &self,
        name: &PrinterName,
        requested: &[&str],
    ) -> Result<Vec<Attribute>, Failure> {
        self.run(|client| client.printer_attributes(name, requested))
    }

    fn print(&self, name: &PrinterName, pdf: &[u8], job_name: &str) -> Result<JobId, Failure> {
        let pdf_type = MimeType::new("application/pdf").map_err(|_| Failure::Other)?;
        self.run(|client| client.print_job(name, pdf, &pdf_type, job_name))
    }

    fn printer(&self, name: &PrinterName) -> Result<Printer, Failure> {
        self.run(|client| client.get_printer(name))
    }

    fn queued(&self, name: &PrinterName) -> Result<usize, Failure> {
        let query = JobsQuery {
            printer: Some(name.clone()),
            mine_only: false,
            ..JobsQuery::default()
        };
        self.run(|client| client.get_jobs(&query))
            .map(|jobs| jobs.len())
    }

    fn change(&self, change: Change, name: &PrinterName) -> Result<(), Failure> {
        let done = match change {
            Change::Default => self.admin.set_default(name),
            Change::Enable(enabled) => self.admin.set_enabled(name, enabled),
            Change::Accept(accepting) => self.admin.set_accepting(name, accepting),
            Change::Remove => self.admin.remove(name),
        };
        done.map_err(Failure::from)
    }

    fn add(&self, printer: &NewPrinter) -> Result<(), Failure> {
        self.admin.add(printer).map_err(Failure::from)
    }

    fn ppds(&self, query: &PpdQuery) -> Result<Vec<Ppd>, Failure> {
        self.run(|client| client.get_ppds(query))
    }
}

#[cfg(test)]
mod change_tests;
#[cfg(test)]
mod queue_tests;
#[cfg(test)]
mod tests;
