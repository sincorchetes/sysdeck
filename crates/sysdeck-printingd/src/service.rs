//! `org.sysdeck.Printing1`. **Every method is for owners only** (the panel, the bar and the jobs
//! window), who come in at the door of the service; on the session bus every call is refused and
//! only the signals are said. What is told of a job is its metadata; never a document. An action
//! names the job as the user saw it and is checked again before it is done (`act`).

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use sysdeck_core::printing_service::{JobRow, PrinterDetail, PrinterRow, Status};
pub use sysdeck_core::printing_service::{NAME, PATH};
use sysdeck_owners::{Owners, door::caller, reason};
use tokio::{
    runtime::Handle,
    sync::{Notify, mpsc::UnboundedReceiver},
};
use zbus::{Connection, interface, message::Header, object_server::SignalEmitter};

use crate::{
    act::{Pin, Refused, act},
    cups::{Action, Cups},
    failure::Failure,
    settings::Choices,
    state::{Change, State},
};

pub struct Service {
    state: Arc<Mutex<State>>,
    owners: Arc<dyn Owners>,
    cups: Arc<dyn Cups>,
    user: String,
    /// The runtime of the service: zbus answers on a thread of its own, where there is none.
    runtime: Handle,
    /// What the user chose, read again by `Reload`.
    choices: Choices,
    /// Told after an action, so that the answer is read at once.
    wake: Arc<Notify>,
}

impl Service {
    pub fn new(
        state: Arc<Mutex<State>>,
        owners: Arc<dyn Owners>,
        cups: Arc<dyn Cups>,
        user: String,
        wake: Arc<Notify>,
        runtime: Handle,
        choices: Choices,
    ) -> Self {
        Self {
            state,
            owners,
            cups,
            user,
            runtime,
            choices,
            wake,
        }
    }

    /// The same service, told who may call by `owners`: the bus and the door share the state.
    pub fn told_by(&self, owners: Arc<dyn Owners>) -> Self {
        Self {
            state: self.state.clone(),
            owners,
            cups: self.cups.clone(),
            user: self.user.clone(),
            runtime: self.runtime.clone(),
            choices: self.choices.clone(),
            wake: self.wake.clone(),
        }
    }

    /// Lets the call through if its sender is an owner, and notes who did what. Never a title.
    async fn enter(&self, header: &Header<'_>, what: &str) -> Result<(), Failure> {
        let sender = caller(header);
        self.owners.check(sender).await.map_err(|denied| {
            let why = reason(&denied);
            eprintln!("sysdeck-printingd: {sender} is refused: {why}");
            Failure::NotOwner(why)
        })?;
        eprintln!("sysdeck-printingd: {sender} {what}");
        Ok(())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn do_action(
        &self,
        header: &Header<'_>,
        action: Action,
        pin: Pin<'_>,
    ) -> Result<(), Failure> {
        self.enter(header, &format!("asks {action:?} of job {}", pin.id))
            .await?;
        let (cups, user) = (self.cups.clone(), self.user.clone());
        let (printer, uuid, id) = (pin.printer.to_owned(), pin.uuid.to_owned(), pin.id);
        let done = self
            .runtime
            .spawn_blocking(move || {
                let pin = Pin {
                    printer: &printer,
                    id,
                    uuid: &uuid,
                };
                act(cups.as_ref(), &user, action, &pin)
            })
            .await
            .map_err(|_| Failure::Failed("the action did not finish".into()))?;
        self.wake.notify_one();
        done.map_err(|refused| match refused {
            Refused::Missing(why) => Failure::Missing(why),
            Refused::Changed(why) => Failure::Changed(why),
            Refused::Failed(why) => Failure::Failed(why),
        })
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[interface(name = "org.sysdeck.Printing1")]
impl Service {
    async fn status(&self, #[zbus(header)] header: Header<'_>) -> Result<Status, Failure> {
        self.enter(&header, "asks the status").await?;
        Ok(self.state().status(now()))
    }

    async fn list_printers(
        &self,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Vec<PrinterRow>, Failure> {
        self.enter(&header, "lists the printers").await?;
        Ok(self.state().list_printers())
    }

    async fn list_printer_details(
        &self,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Vec<PrinterDetail>, Failure> {
        self.enter(&header, "lists the printers in detail").await?;
        Ok(self.state().list_printer_details())
    }

    async fn list_jobs(&self, #[zbus(header)] header: Header<'_>) -> Result<Vec<JobRow>, Failure> {
        self.enter(&header, "lists the jobs").await?;
        Ok(self.state().list_jobs())
    }

    async fn cancel(
        &self,
        printer: &str,
        id: u32,
        uuid: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        self.do_action(&header, Action::Cancel, Pin { printer, id, uuid })
            .await
    }

    async fn hold(
        &self,
        printer: &str,
        id: u32,
        uuid: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        self.do_action(&header, Action::Hold, Pin { printer, id, uuid })
            .await
    }

    async fn release(
        &self,
        printer: &str,
        id: u32,
        uuid: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        self.do_action(&header, Action::Release, Pin { printer, id, uuid })
            .await
    }

    async fn retry(
        &self,
        printer: &str,
        id: u32,
        uuid: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), Failure> {
        self.do_action(&header, Action::Retry, Pin { printer, id, uuid })
            .await
    }

    /// Reads the settings again (the user changed them): whether a notice says the name of a
    /// document takes effect with the next notice.
    async fn reload(&self, #[zbus(header)] header: Header<'_>) -> Result<(), Failure> {
        self.enter(&header, "reloads the settings").await?;
        self.choices.reload();
        Ok(())
    }

    /// The jobs changed. It carries nothing: whoever listens asks `ListJobs`.
    #[zbus(signal)]
    async fn jobs_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// The printers changed, or CUPS came or went. It carries nothing.
    #[zbus(signal)]
    async fn printers_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Tells the bus what changed, for as long as the changes come.
pub async fn announce(connection: Connection, mut changes: UnboundedReceiver<Change>) {
    let Ok(emitter) = SignalEmitter::new(&connection, PATH) else {
        return;
    };
    while let Some(change) = changes.recv().await {
        if change.jobs {
            let _ = Service::jobs_changed(&emitter).await;
        }
        if change.printers {
            let _ = Service::printers_changed(&emitter).await;
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reload_tests;

#[cfg(test)]
mod door_tests;
