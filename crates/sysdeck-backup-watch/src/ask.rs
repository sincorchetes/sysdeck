//! Asking the service of the system how the backups stand. **One method, `Summary`, and no other**:
//! the connection to the system bus is unprivileged and is made for that call alone (the exception
//! that `docs/design/backups.md` records, as the indicators of Wi-Fi and Bluetooth have for theirs); the
//! list of volumes, the calendar and the runs, which ask polkit, are the panel's. What it answers is
//! read through `Summary::from_wire`, and what the service would never say is no answer.

use std::{sync::Arc, time::Duration};

use futures_util::future::BoxFuture;
use sysdeck_core::backups::{
    BACKUPS_NAME, BACKUPS_PATH,
    summary::{Summary, Wire},
};
use tokio::{sync::Mutex, time::timeout};
use zbus::{Connection, Proxy};

const INTERFACE: &str = "org.sysdeck.Backups1";
const METHOD: &str = "Summary";
/// The service of the system is started by the bus when it is asked, and may take a moment.
const WAIT: Duration = Duration::from_secs(10);

pub trait Summaries: Send + Sync {
    /// `None` when the service did not answer in time, or answered what it would never say.
    fn summary(&self) -> BoxFuture<'_, Option<Summary>>;
}

/// How a connection is made.
pub type Connect = Arc<dyn Fn() -> BoxFuture<'static, Option<Connection>> + Send + Sync>;

/// The summary from a bus. The connection is made when it is first needed and **made again after a
/// failure**, so a service that was restarted, or a bus that was away, is found again.
pub struct OnBus {
    connect: Connect,
    connection: Mutex<Option<Connection>>,
}

impl OnBus {
    /// The system bus.
    pub fn system() -> Self {
        Self::connecting(Arc::new(|| {
            Box::pin(async { Connection::system().await.ok() })
        }))
    }

    /// Any bus, made by `connect` each time one is needed (the tests have a bus of their own).
    pub fn connecting(connect: Connect) -> Self {
        Self {
            connect,
            connection: Mutex::new(None),
        }
    }
}

impl Summaries for OnBus {
    fn summary(&self) -> BoxFuture<'_, Option<Summary>> {
        Box::pin(async move {
            let mut held = self.connection.lock().await;
            if held.is_none() {
                *held = (self.connect)().await;
            }
            let connection = held.clone()?;
            let answered = timeout(WAIT, call(&connection)).await;
            if let Ok(Some(summary)) = answered {
                return Some(summary);
            }
            *held = None;
            None
        })
    }
}

async fn call(connection: &Connection) -> Option<Summary> {
    let proxy = Proxy::new(connection, BACKUPS_NAME, BACKUPS_PATH, INTERFACE)
        .await
        .ok()?;
    let reply = proxy.call_method(METHOD, &()).await.ok()?;
    let wire: Wire = reply.body().deserialize().ok()?;
    Summary::from_wire(wire).ok()
}
