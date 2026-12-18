//! What the panel asks of CUPS, as a trait: the panel never holds a `Client`, so a test puts a
//! fake in its place. [`Ipp`] is the real one, over the socket of cupsd.

use sysdeck_ipp::{
    Client, Error, Job, JobId, JobsQuery, MimeType, Printer, PrinterName, codes::Status,
    wire::Attribute,
};

/// Why a call to CUPS did not give an answer, in the words a panel can tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The socket is missing, refuses, or cupsd is silent past the deadline.
    NotRunning,
    /// cupsd says an administrator must allow it: the panel does not retry.
    NeedsAuthorization,
    /// cupsd does not know it (any more).
    Gone,
    Other,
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
    fn act(&self, action: Action, id: JobId) -> Result<(), Failure>;
    /// Attributes of one printer, as it sent them (untrusted).
    fn attributes(&self, name: &PrinterName, requested: &[&str])
    -> Result<Vec<Attribute>, Failure>;
    /// Sends a PDF to a printer as a job of the user.
    fn print(&self, name: &PrinterName, pdf: &[u8], job_name: &str) -> Result<JobId, Failure>;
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
pub struct Ipp(Client);

impl Ipp {
    pub fn local() -> Self {
        Self::new(Client::local())
    }

    pub(crate) fn new(client: Client) -> Self {
        Self(client)
    }
}

impl PrintBackend for Ipp {
    fn printers(&self) -> Result<Printers, Failure> {
        let list = self.0.get_printers()?;
        let default = match self.0.get_default() {
            Ok(printer) => Some(printer.name),
            Err(error) if no_default(&error) => None,
            Err(error) => return Err(error.into()),
        };
        Ok(Printers { list, default })
    }

    fn jobs(&self) -> Result<Vec<Job>, Failure> {
        Ok(self.0.get_jobs(&JobsQuery::default())?)
    }

    fn job(&self, id: JobId) -> Result<Job, Failure> {
        Ok(self.0.get_job(id)?)
    }

    fn act(&self, action: Action, id: JobId) -> Result<(), Failure> {
        Ok(match action {
            Action::Cancel => self.0.cancel_job(id),
            Action::Hold => self.0.hold_job(id),
            Action::Release => self.0.release_job(id),
        }?)
    }

    fn attributes(
        &self,
        name: &PrinterName,
        requested: &[&str],
    ) -> Result<Vec<Attribute>, Failure> {
        Ok(self.0.printer_attributes(name, requested)?)
    }

    fn print(&self, name: &PrinterName, pdf: &[u8], job_name: &str) -> Result<JobId, Failure> {
        let pdf_type = MimeType::new("application/pdf").map_err(|_| Failure::Other)?;
        Ok(self.0.print_job(name, pdf, &pdf_type, job_name)?)
    }
}

#[cfg(test)]
mod tests;
