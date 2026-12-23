//! The connection to `org.freedesktop.UDisks2` on the system bus.
//!
//! UDisks2 is a system service that asks polkit itself (`org.freedesktop.udisks2.manage-md-raid`
//! and the others of its modules). Every change is sent with `ALLOW_INTERACTIVE_AUTH`, because
//! it is only sent from a deliberate key press of the user, so the text agent of the TUI can
//! ask for the password. No service, capability or polkit action of ours is involved.

use std::{num::NonZeroUsize, time::Duration};

use futures_util::StreamExt;
use tokio::sync::{OnceCell, mpsc};
use zbus::{Connection, MatchRule, MessageStream, Proxy, message::Type};

use crate::props::{MANAGER, Objects, ROOT, clean};

pub use trouble::{Trouble, trouble};

mod trouble;

pub const SERVICE: &str = "org.freedesktop.UDisks2";
const OBJ_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const IF_MANAGER: &str = "org.freedesktop.UDisks2.Manager";
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// The system bus, with the modules of UDisks2 (LVM2, Btrfs) asked for. UDisks2 loads them on
/// demand, when a client asks with `EnableModules`: found on a real system, where without it
/// `Manager.BTRFS` and the LVM2 interfaces were not there. An older UDisks2 that does not know the
/// call, or one that loads them at startup, answers an error that is not a reason to stop.
async fn system_with_modules() -> zbus::Result<Connection> {
    let connection = Connection::system().await?;
    enable_modules(&connection).await;
    Ok(connection)
}

async fn enable_modules(connection: &Connection) {
    if let Ok(manager) = Proxy::new(connection, SERVICE, MANAGER, IF_MANAGER).await {
        let _ = manager.call::<_, _, ()>("EnableModules", &(true,)).await;
    }
}

/// The connection, made when it is first needed.
#[derive(Default)]
pub struct Conn {
    connection: OnceCell<Connection>,
}

impl Conn {
    #[cfg(test)]
    pub fn over(connection: Connection) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self { connection: cell }
    }

    pub async fn connect(&self) -> Result<&Connection, Trouble> {
        self.connection
            .get_or_try_init(system_with_modules)
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))
    }

    pub async fn proxy<'a>(
        &'a self,
        path: &'a str,
        interface: &'static str,
    ) -> Result<Proxy<'a>, Trouble> {
        Proxy::new(self.connect().await?, SERVICE, path, interface)
            .await
            .map_err(trouble)
    }

    /// Everything UDisks2 describes.
    pub async fn objects(&self) -> Result<Objects, Trouble> {
        self.proxy(ROOT, OBJ_MANAGER)
            .await?
            .call("GetManagedObjects", &())
            .await
            .map_err(trouble)
    }

    /// Says on `events` whenever UDisks2 announces a change, for as long as it is open.
    pub async fn watch(&self, events: mpsc::Sender<()>) -> Result<(), Trouble> {
        let conn = self.connect().await?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .path_namespace(ROOT)
            .build()
            .map_err(trouble)?;
        let mut stream = MessageStream::for_match_rule(rule, conn, Some(QUEUED_SIGNALS))
            .await
            .map_err(trouble)?;
        while !events.is_closed() {
            match tokio::time::timeout(Duration::from_secs(3), stream.next()).await {
                Ok(Some(_)) => {
                    let _ = events.try_send(());
                }
                Ok(None) => return Err(Trouble::other("the bus closed the connection")),
                Err(_) => {}
            }
        }
        Ok(())
    }
}

/// Calls a method of an object that changes something, asking polkit interactively.
macro_rules! change {
    ($conn:expr, $path:expr, $iface:expr, $method:expr, $body:expr) => {
        $crate::udisks::change!($conn, $path, $iface, $method, $body, ())
    };
    ($conn:expr, $path:expr, $iface:expr, $method:expr, $body:expr, $ret:ty) => {
        $conn
            .proxy($path, $iface)
            .await?
            .call_with_flags::<_, _, $ret>(
                $method,
                zbus::proxy::MethodFlags::ALLOW_INTERACTIVE_AUTH,
                $body,
            )
            .await
            .map(|_| ())
            .map_err($crate::udisks::trouble)
    };
}
pub(crate) use change;

#[cfg(test)]
mod modules_tests {
    use std::sync::{Arc, Mutex};

    use sysdeck_testutil::PrivateBus;
    use zbus::interface;

    use super::*;

    struct Manager(Arc<Mutex<Vec<bool>>>);

    #[interface(name = "org.freedesktop.UDisks2.Manager")]
    impl Manager {
        fn enable_modules(&self, enable: bool) {
            self.0.lock().unwrap().push(enable);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_modules_are_asked_for_and_a_udisks2_that_does_not_know_the_call_is_no_trouble() {
        let bus = PrivateBus::start();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let service = bus
            .builder()
            .name(SERVICE)
            .serve_at(MANAGER, Manager(asked.clone()))
            .build()
            .await
            .unwrap();
        enable_modules(&bus.connect().await).await;
        assert_eq!(*asked.lock().unwrap(), [true]);
        drop(service);
        let empty = PrivateBus::start();
        enable_modules(&empty.connect().await).await;
    }
}
