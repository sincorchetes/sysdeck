//! What the user does with a job of theirs, **pinned to what they saw**: the job is read again
//! right before acting and nothing is done unless it is still the same one (same uuid, printer
//! and owner) and in a state the action fits. A job that has no uuid cannot be pinned, so it is
//! never acted on.

use sysdeck_core::printing_service::MOST_REASON;
use sysdeck_ipp::{Error, Job, JobId, JobState, codes::Status, sanitize};

use crate::cups::{Action, Cups};

/// Why nothing was done.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Missing(String),
    Changed(String),
    Failed(String),
}

/// What the user saw: the printer, the id and the uuid of the job.
pub struct Pin<'a> {
    pub printer: &'a str,
    pub id: u32,
    pub uuid: &'a str,
}

pub fn act(cups: &dyn Cups, user: &str, action: Action, pin: &Pin) -> Result<(), Refused> {
    let id = i32::try_from(pin.id)
        .ok()
        .and_then(|id| JobId::new(id).ok())
        .ok_or_else(|| Refused::Missing("there is no such job".into()))?;
    let job = cups.job(id).map_err(|error| match error {
        Error::Ipp { status, .. } if status == Status::NOT_FOUND => {
            Refused::Missing("the job is gone".into())
        }
        other => Refused::Failed(describe(&other)),
    })?;
    still_the_same(&job, user, pin)?;
    if !fits(action, job.state) {
        return Err(Refused::Changed("the job is in another state now".into()));
    }
    cups.act(action, id).map_err(|error| match error {
        Error::Ipp { status, .. } if status == Status::NOT_POSSIBLE => {
            Refused::Failed("the document is gone, it cannot be printed again".into())
        }
        other => Refused::Failed(describe(&other)),
    })
}

fn still_the_same(job: &Job, user: &str, pin: &Pin) -> Result<(), Refused> {
    let uuid = job.uuid.as_ref().map(|uuid| uuid.as_str());
    if uuid.is_none() || uuid != Some(pin.uuid) {
        return Err(Refused::Changed(
            "the job is not the one that was shown".into(),
        ));
    }
    if job.owner.as_str() != user {
        return Err(Refused::Changed("the job is not the user's".into()));
    }
    if job.printer.as_ref().map(|name| name.as_str()) != Some(pin.printer) {
        return Err(Refused::Changed("the job is on another printer now".into()));
    }
    Ok(())
}

/// The states an action makes sense in.
fn fits(action: Action, state: JobState) -> bool {
    match action {
        Action::Cancel => !state.is_final(),
        Action::Hold => state == JobState::Pending,
        Action::Release => state == JobState::Held,
        Action::Retry => state.is_final(),
    }
}

/// A line for the user about what went wrong with cupsd, bounded.
pub fn describe(error: &Error) -> String {
    match error {
        Error::NotRunning => "CUPS is not running".into(),
        Error::Timeout => "CUPS did not answer in time".into(),
        Error::Ipp { message, .. } => sanitize(message.as_str(), MOST_REASON),
        _ => "CUPS gave an answer that cannot be used".into(),
    }
}

#[cfg(test)]
mod tests;
