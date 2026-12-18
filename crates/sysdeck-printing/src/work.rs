//! What a job of the panel does with the backend, on a thread that may block: read, or act on
//! one job. An action is pinned: the job the user saw is the one that is changed, or nothing is.

use sysdeck_ipp::{Job, JobId, JobState, Ppd, PpdQuery, Printer, PrinterName};

use crate::{
    backend::{Action, Failure, PrintBackend, Printers},
    change::{Change, PrinterPin},
    discovery::Found,
    helper::NewPrinter,
    testpage,
};

/// A job as the user saw it when they chose to act on it. The id alone is not enough: cupsd may
/// have finished that job and given the number to another one (the uuid and the owner tell).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub id: JobId,
    uuid: Option<String>,
    owner: String,
}

impl Pin {
    pub fn of(job: &Job) -> Self {
        Self {
            id: job.id,
            uuid: job.uuid.as_ref().map(|uuid| uuid.as_str().to_owned()),
            owner: job.owner.as_str().to_owned(),
        }
    }

    /// Whether `job`, read just now, is the one that was pinned.
    pub fn is(&self, job: &Job) -> bool {
        job.id == self.id
            && job.owner.as_str() == self.owner
            && job.uuid.as_ref().map(|uuid| uuid.as_str()) == self.uuid.as_deref()
    }
}

impl Action {
    /// Whether the action makes sense for a job in this state.
    pub fn allowed(self, state: JobState) -> bool {
        match self {
            Self::Cancel => !state.is_final(),
            Self::Hold => matches!(state, JobState::Pending),
            Self::Release => matches!(state, JobState::Held),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Printers,
    Jobs,
    Act(Action, Pin),
    /// A test page for this printer, as it was listed, at this time (seconds since the epoch).
    TestPage {
        printer: Printer,
        is_default: bool,
        when: i64,
    },
    /// A change of an administrator to the printer as the user saw it.
    Change(Change, PrinterPin),
    /// Reads the printer and how many jobs wait on it, to ask before it is removed.
    PrepareRemoval(PrinterName),
    /// The installed PPDs that fit the query.
    Ppds(PpdQuery),
    /// A new queue.
    Add(NewPrinter),
}

/// How an action ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The job is gone, finished, or no longer the one that was chosen: nothing was sent.
    Changed,
    Refused(Failure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Printers(Result<Printers, Failure>),
    Jobs(Result<Vec<Job>, Failure>),
    /// What a look for printers found, USB and network.
    Found(Found),
    /// How the action ended, and the queue as it is after it.
    Acted(Action, Outcome, Result<Vec<Job>, Failure>),
    /// The test page was queued as this job on this printer, or why not.
    Printed(PrinterName, Result<JobId, Failure>),
    /// How a change of a printer ended, and the printers as they are after it.
    Changed(Change, Outcome, Result<Printers, Failure>),
    /// The printer to remove, pinned as it is now, with the jobs that wait on it.
    Prepared(Result<PrinterPin, Failure>),
    /// The installed PPDs that were asked for.
    Ppds(Result<Vec<Ppd>, Failure>),
    /// How the add ended, and the printers as they are after it.
    Added(Outcome, Result<Printers, Failure>),
}

pub fn run(backend: &dyn PrintBackend, request: Request) -> Reply {
    match request {
        Request::Printers => Reply::Printers(backend.printers()),
        Request::Jobs => Reply::Jobs(backend.jobs()),
        Request::Act(action, pin) => {
            Reply::Acted(action, act(backend, action, &pin), backend.jobs())
        }
        Request::TestPage {
            printer,
            is_default,
            when,
        } => Reply::Printed(
            printer.name.clone(),
            test_page(backend, &printer, is_default, when),
        ),
        Request::Change(change, pin) => {
            Reply::Changed(change, apply(backend, change, &pin), backend.printers())
        }
        Request::PrepareRemoval(name) => Reply::Prepared(prepare(backend, &name)),
        Request::Ppds(query) => Reply::Ppds(backend.ppds(&query)),
        Request::Add(printer) => Reply::Added(add(backend, &printer), backend.printers()),
    }
}

/// Adds the queue unless the name is taken now: a queue that someone else made under it since
/// the user filled the form is not replaced.
fn add(backend: &dyn PrintBackend, printer: &NewPrinter) -> Outcome {
    match backend.printer(&printer.name) {
        Err(Failure::Gone) => {}
        Ok(_) => return Outcome::Changed,
        Err(failure) => return Outcome::Refused(failure),
    }
    match backend.add(printer) {
        Ok(()) => Outcome::Done,
        Err(failure) => Outcome::Refused(failure),
    }
}

fn prepare(backend: &dyn PrintBackend, name: &PrinterName) -> Result<PrinterPin, Failure> {
    let printer = backend.printer(name)?;
    let queued = backend.queued(name)?;
    Ok(PrinterPin::of(&printer, queued))
}

/// Reads the printer again right before the change, and makes it only if it is still the pinned
/// one.
fn apply(backend: &dyn PrintBackend, change: Change, pin: &PrinterPin) -> Outcome {
    match backend.printer(&pin.name) {
        Ok(printer) if pin.is(&printer, change) => {}
        Ok(_) | Err(Failure::Gone) => return Outcome::Changed,
        Err(failure) => return Outcome::Refused(failure),
    }
    match backend.change(change, &pin.name) {
        Ok(()) => Outcome::Done,
        Err(Failure::Gone) => Outcome::Changed,
        Err(failure) => Outcome::Refused(failure),
    }
}

/// Reads what the printer says about itself, makes the page and queues it. A printer that
/// cannot say more than its name still gets a page, with "not reported" in the blanks.
fn test_page(
    backend: &dyn PrintBackend,
    printer: &Printer,
    is_default: bool,
    when: i64,
) -> Result<JobId, Failure> {
    let extra = match backend.attributes(&printer.name, &testpage::ATTRIBUTES) {
        Err(failure) if failure.is_unreachable() => return Err(failure),
        other => other.unwrap_or_default(),
    };
    let facts = testpage::Facts {
        printer,
        is_default,
        extra: &extra,
        when,
        version: env!("CARGO_PKG_VERSION"),
    };
    backend.print(&printer.name, &testpage::pdf(&facts), testpage::JOB_NAME)
}

/// Reads the job again right before acting, and acts only if it is still the pinned one.
fn act(backend: &dyn PrintBackend, action: Action, pin: &Pin) -> Outcome {
    let job = match backend.job(pin.id) {
        Ok(job) if pin.is(&job) && action.allowed(job.state) => job,
        Ok(_) | Err(Failure::Gone) => return Outcome::Changed,
        Err(failure) => return Outcome::Refused(failure),
    };
    match backend.act(action, &job) {
        Ok(()) => Outcome::Done,
        Err(Failure::Gone) => Outcome::Changed,
        Err(failure) => Outcome::Refused(failure),
    }
}

#[cfg(test)]
mod change_tests;
#[cfg(test)]
mod test_page_tests;
#[cfg(test)]
mod tests;
