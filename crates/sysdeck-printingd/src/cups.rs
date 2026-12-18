//! What the service asks of CUPS, as a trait so that the state, the actions and the loops are
//! tested with no cupsd. The real one is `sysdeck-ipp`; every call blocks, so the service makes
//! it from a thread that may.

use std::time::Duration;

use sysdeck_core::printing_service::MOST_JOBS;
use sysdeck_ipp::{
    Client, Error, Event, Job, JobId, JobsQuery, Printer, SubscriptionId, WhichJobs,
};

/// What the user may do with a job of theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Cancel,
    Hold,
    Release,
    Retry,
}

pub trait Cups: Send + Sync {
    fn printers(&self) -> Result<Vec<Printer>, Error>;
    /// The default printer of the system, if there is one.
    fn default_name(&self) -> Option<String>;
    /// The jobs of the user, in any state that cupsd still remembers.
    fn jobs(&self) -> Result<Vec<Job>, Error>;
    fn job(&self, id: JobId) -> Result<Job, Error>;
    fn act(&self, action: Action, id: JobId) -> Result<(), Error>;
    fn subscribe(&self, lease: Duration) -> Result<SubscriptionId, Error>;
    fn renew(&self, id: SubscriptionId, lease: Duration) -> Result<(), Error>;
    fn unsubscribe(&self, id: SubscriptionId) -> Result<(), Error>;
}

/// The events that make the service ask again.
pub const EVENTS: [Event; 4] = [
    Event::JobCreated,
    Event::JobStateChanged,
    Event::PrinterStateChanged,
    Event::PrinterStopped,
];

pub struct OnCups(Client);

impl OnCups {
    /// The cupsd of the system, as the user who runs the service.
    pub fn local() -> Self {
        Self(Client::local())
    }

    pub fn new(client: Client) -> Self {
        Self(client)
    }
}

impl Cups for OnCups {
    fn printers(&self) -> Result<Vec<Printer>, Error> {
        self.0.get_printers()
    }

    fn default_name(&self) -> Option<String> {
        self.0
            .get_default()
            .ok()
            .map(|printer| printer.name.as_str().to_owned())
    }

    fn jobs(&self) -> Result<Vec<Job>, Error> {
        self.0.get_jobs(&JobsQuery {
            which: WhichJobs::All,
            mine_only: true,
            limit: MOST_JOBS,
            ..JobsQuery::default()
        })
    }

    fn job(&self, id: JobId) -> Result<Job, Error> {
        self.0.get_job(id)
    }

    fn act(&self, action: Action, id: JobId) -> Result<(), Error> {
        match action {
            Action::Cancel => self.0.cancel_job(id),
            Action::Hold => self.0.hold_job(id),
            Action::Release => self.0.release_job(id),
            Action::Retry => self.0.restart_job(id),
        }
    }

    fn subscribe(&self, lease: Duration) -> Result<SubscriptionId, Error> {
        self.0.create_subscription(&EVENTS, lease)
    }

    fn renew(&self, id: SubscriptionId, lease: Duration) -> Result<(), Error> {
        self.0.renew_subscription(id, lease)
    }

    fn unsubscribe(&self, id: SubscriptionId) -> Result<(), Error> {
        self.0.cancel_subscription(id)
    }
}
