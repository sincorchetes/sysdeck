//! The prompter that came in at the door (N-01; `docs/design/keyring.md`, "The door"). Who it is
//! was told by the handshake: the probe of programs looked at the process that wrote each of its
//! frames, so there is nothing left to tell by a name of the bus. The bus only starts it.
//!
//! One prompter is inside at a time, and one is let in only while the keyring waits for it: the
//! keyring asked the bus to start it and has none. A prompter that knocks at any other moment is
//! sent away, so a second one, even the installed file started by another program, cannot take
//! the place of the one that asks the user.

use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};

use futures_util::future::BoxFuture;
use sysdeck_core::keyring::prompt::{NAME, PrompterProxy};
use sysdeck_serving::patience::within;
use tokio::sync::Notify;
use zbus::{Connection, fdo::DBusProxy, names::WellKnownName};

use super::Unreachable;

/// The file name of the prompter, as it is installed: the name the probe of programs lets in.
pub const PROGRAM: &str = "sysdeck-keyring-prompt";

/// How long a prompter that was started has to come in.
pub const WAIT: Duration = Duration::from_secs(10);

/// Makes a prompter start: the bus, in the service. False if it cannot be started, and none is to
/// be waited for.
type Start = Box<dyn Fn() -> BoxFuture<'static, bool> + Send + Sync>;

/// The connection of the prompter that is inside, and whether one is awaited.
#[derive(Default)]
struct Slot {
    inside: Option<(u64, Connection)>,
    awaited: usize,
    next: u64,
}

pub struct Inside {
    slot: Mutex<Slot>,
    came: Notify,
    start: Start,
    wait: Duration,
}

/// What `came_in` gives back for a prompter that was let in, to say that it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seat(u64);

impl Inside {
    /// With `start` to make one start, and `wait` for it to come in.
    pub fn new(
        start: impl Fn() -> BoxFuture<'static, bool> + Send + Sync + 'static,
        wait: Duration,
    ) -> Self {
        Self {
            slot: Mutex::default(),
            came: Notify::new(),
            start: Box::new(start),
            wait,
        }
    }

    /// Started by the session bus, which runs `sysdeck-keyring-prompt` for its name, and waited
    /// for `wait`. A bus that cannot start it (no prompter is installed) is not waited on.
    /// Whether it started is told by whether it comes in: who holds the name on the bus is never
    /// asked anything.
    pub fn started_by(session: Connection, wait: Duration) -> Self {
        Self::new(
            move || {
                let session = session.clone();
                Box::pin(async move {
                    let (Ok(bus), Ok(name)) = (
                        DBusProxy::new(&session).await,
                        WellKnownName::try_from(NAME),
                    ) else {
                        return false;
                    };
                    bus.start_service_by_name(name, 0).await.is_ok()
                })
            },
            wait,
        )
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A prompter came in at the door on `connection`. `None` if it is not awaited, or one is
    /// inside already: it is to be sent away.
    pub fn came_in(&self, connection: Connection) -> Option<Seat> {
        let mut slot = self.slot();
        if slot.awaited == 0 || slot.inside.is_some() {
            return None;
        }
        slot.next += 1;
        let seat = slot.next;
        slot.inside = Some((seat, connection));
        drop(slot);
        self.came.notify_waiters();
        Some(Seat(seat))
    }

    /// For the tests: `connection` is inside, awaited or not.
    #[cfg(test)]
    pub(crate) fn seat(&self, connection: Connection) {
        let mut slot = self.slot();
        slot.next += 1;
        slot.inside = Some((slot.next, connection));
    }

    /// The prompter of `seat` hung up.
    pub fn went(&self, seat: Seat) {
        let mut slot = self.slot();
        if slot
            .inside
            .as_ref()
            .is_some_and(|(held, _)| *held == seat.0)
        {
            slot.inside = None;
        }
    }

    fn connection(&self) -> Option<Connection> {
        self.slot()
            .inside
            .as_ref()
            .map(|(_, connection)| connection.clone())
    }

    /// The prompter to ask: the one inside, or one that is started now and comes in in time.
    pub async fn prompter(&self) -> Result<PrompterProxy<'static>, Unreachable> {
        let connection = match self.connection() {
            Some(connection) => connection,
            None => self.await_one().await?,
        };
        PrompterProxy::new(&connection)
            .await
            .map_err(|_| Unreachable)
    }

    async fn await_one(&self) -> Result<Connection, Unreachable> {
        let came = self.came.notified();
        tokio::pin!(came);
        came.as_mut().enable();
        self.slot().awaited += 1;
        let _awaiting = Awaiting(self);
        // One that came in between the look above and now is not waited for.
        if let Some(connection) = self.connection() {
            return Ok(connection);
        }
        // The start is in the wait: a bus that takes long to start it is a prompter that is late.
        // Not a timer of tokio: the call can be polled by the executor of zbus, which has none.
        let start = (self.start)();
        let _ = within(self.wait, async move {
            if start.await {
                came.await;
            }
        })
        .await;
        self.connection().ok_or(Unreachable)
    }
}

/// While it lives a prompter is awaited.
struct Awaiting<'a>(&'a Inside);

impl Drop for Awaiting<'_> {
    fn drop(&mut self) {
        self.0.slot().awaited -= 1;
    }
}

#[cfg(test)]
#[path = "inside_tests.rs"]
mod tests;
