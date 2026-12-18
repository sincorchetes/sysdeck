//! The admin writes, through `cups-pk-helper` on the system bus (`docs/design/printing.md`,
//! Decision 2). The helper asks polkit itself, with the user's interaction allowed, so the polkit
//! agent of the TUI asks for the password; this crate adds no action and holds no privilege.

use std::future::Future;

use sysdeck_ipp::{PpdName, PrinterName};
use tokio::runtime::Handle;
use zbus::{Connection, fdo};

use crate::connection::DeviceUri;

/// The PPD name that cupsd takes for a driverless queue (IPP Everywhere).
pub const DRIVERLESS: &str = "everywhere";

/// The driver of a new queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Driver {
    /// IPP Everywhere: the printer says what it prints.
    Driverless,
    /// A PPD that cupsd lists as installed.
    Installed(PpdName),
}

impl Driver {
    fn ppd(&self) -> &str {
        match self {
            Self::Driverless => DRIVERLESS,
            Self::Installed(name) => name.as_str(),
        }
    }
}

/// A queue to add, made of parts that were validated: no text typed by the user reaches the
/// helper as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPrinter {
    pub name: PrinterName,
    pub uri: DeviceUri,
    pub driver: Driver,
}

const NOT_PRIVILEGED: &str = "org.opensuse.CupsPkHelper.Mechanism.NotPrivileged";

/// The methods of the helper that the panel uses. Each answers with a text of error, empty
/// when it went well.
#[zbus::proxy(
    interface = "org.opensuse.CupsPkHelper.Mechanism",
    default_service = "org.opensuse.CupsPkHelper.Mechanism",
    default_path = "/"
)]
trait Mechanism {
    fn printer_add(
        &self,
        name: &str,
        uri: &str,
        ppd: &str,
        info: &str,
        location: &str,
    ) -> zbus::Result<String>;
    fn printer_delete(&self, name: &str) -> zbus::Result<String>;
    fn printer_set_default(&self, name: &str) -> zbus::Result<String>;
    fn printer_set_enabled(&self, name: &str, enabled: bool) -> zbus::Result<String>;
    fn printer_set_accept_jobs(
        &self,
        name: &str,
        accepting: bool,
        reason: &str,
    ) -> zbus::Result<String>;
}

/// Why an admin write did not happen, in the words a panel can tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminError {
    /// `cups-pk-helper` is not on the bus and cannot be started.
    HelperMissing,
    /// polkit said no (the password was wrong, or the user gave up).
    Denied,
    /// The helper or cupsd refused: the text they give is not shown, it is not ours to trust.
    Failed,
}

/// What an administrator does to a printer. Each call is one request to the helper.
pub trait Admin: Send + Sync + 'static {
    fn add(&self, printer: &NewPrinter) -> Result<(), AdminError>;
    fn remove(&self, name: &PrinterName) -> Result<(), AdminError>;
    /// The default of the system (the `lpoptions` of the user is not written).
    fn set_default(&self, name: &PrinterName) -> Result<(), AdminError>;
    /// "Resume" is `true`, "pause" is `false`.
    fn set_enabled(&self, name: &PrinterName, enabled: bool) -> Result<(), AdminError>;
    /// Whether the queue takes new jobs.
    fn set_accepting(&self, name: &PrinterName, accepting: bool) -> Result<(), AdminError>;
}

/// `cups-pk-helper` over the system bus, opened for each call: admin writes are rare. The
/// calls block, so they are made where blocking is allowed (a `spawn_blocking` of the panel).
pub struct Helper {
    bus: Option<Connection>,
}

impl Helper {
    pub fn system() -> Self {
        Self { bus: None }
    }

    #[cfg(test)]
    pub(crate) fn on(bus: Connection) -> Self {
        Self { bus: Some(bus) }
    }

    /// Runs one method of the helper.
    fn call<F, Fut>(&self, method: F) -> Result<(), AdminError>
    where
        F: FnOnce(MechanismProxy<'static>) -> Fut,
        Fut: Future<Output = zbus::Result<String>>,
    {
        let runtime = Handle::try_current().map_err(|_| AdminError::Failed)?;
        runtime.block_on(async {
            let bus = match &self.bus {
                Some(bus) => bus.clone(),
                None => Connection::system()
                    .await
                    .map_err(|_| AdminError::HelperMissing)?,
            };
            let proxy = MechanismProxy::new(&bus).await.map_err(classify)?;
            let said = method(proxy).await.map_err(classify)?;
            if said.is_empty() {
                Ok(())
            } else {
                Err(AdminError::Failed)
            }
        })
    }
}

fn classify(error: zbus::Error) -> AdminError {
    match &error {
        zbus::Error::MethodError(name, _, _) if name.as_str() == NOT_PRIVILEGED => {
            AdminError::Denied
        }
        zbus::Error::FDO(fdo) if is_missing(fdo) => AdminError::HelperMissing,
        _ => AdminError::Failed,
    }
}

/// The bus has no such service, and cannot start one.
fn is_missing(error: &fdo::Error) -> bool {
    matches!(
        error,
        fdo::Error::ServiceUnknown(_)
            | fdo::Error::NameHasNoOwner(_)
            | fdo::Error::SpawnServiceNotFound(_)
            | fdo::Error::SpawnExecFailed(_)
    )
}

impl Admin for Helper {
    fn add(&self, printer: &NewPrinter) -> Result<(), AdminError> {
        self.call(|helper| async move {
            let (name, uri) = (printer.name.as_str(), printer.uri.as_str());
            helper
                .printer_add(name, uri, printer.driver.ppd(), "", "")
                .await
        })
    }

    fn remove(&self, name: &PrinterName) -> Result<(), AdminError> {
        self.call(|helper| async move { helper.printer_delete(name.as_str()).await })
    }

    fn set_default(&self, name: &PrinterName) -> Result<(), AdminError> {
        self.call(|helper| async move { helper.printer_set_default(name.as_str()).await })
    }

    fn set_enabled(&self, name: &PrinterName, enabled: bool) -> Result<(), AdminError> {
        self.call(|helper| async move { helper.printer_set_enabled(name.as_str(), enabled).await })
    }

    fn set_accepting(&self, name: &PrinterName, accepting: bool) -> Result<(), AdminError> {
        self.call(|helper| async move {
            helper
                .printer_set_accept_jobs(name.as_str(), accepting, "")
                .await
        })
    }
}

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
