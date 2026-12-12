//! Learns from the compositor that nobody is at the machine (`ext-idle-notify`).
//!
//! Documented exception (see AGENTS.md): idleness has no D-Bus source in a Wayland session, so
//! this one protocol is spoken to the user's own compositor. Nothing is drawn and nothing else
//! of the compositor is touched. An application that inhibits idleness (a video) is respected.

use std::error::Error;

use sysdeck_core::session_power::{IdleStep, IdleThen};
use tokio::sync::mpsc;
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{Event, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

type Failure = Box<dyn Error + Send + Sync>;

/// A plan has two steps at most, so more than this waiting means nobody is listening.
const WAITING: usize = 8;

/// What the compositor said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// The machine has been idle long enough for this.
    Due(IdleThen),
    /// Somebody is back after the screen was dimmed.
    Active,
}

/// Where the thread that reads the compositor passes on what it says.
struct Announced(mpsc::Sender<Heard>);

pub struct Idle {
    connection: Connection,
    handle: QueueHandle<Announced>,
    seat: WlSeat,
    notifier: ExtIdleNotifierV1,
    announced: mpsc::Receiver<Heard>,
    plan: Vec<IdleStep>,
    waiting: Vec<ExtIdleNotificationV1>,
}

impl Idle {
    /// Connects to the compositor of the session, if it can tell of idleness.
    pub fn connect() -> Result<Self, Failure> {
        Self::over(Connection::connect_to_env()?)
    }

    fn over(connection: Connection) -> Result<Self, Failure> {
        let (globals, mut queue) = registry_queue_init::<Announced>(&connection)?;
        let handle = queue.handle();
        let seat = globals.bind(&handle, 1..=1, ())?;
        let notifier = globals.bind(&handle, 1..=1, ())?;
        let (tell, announced) = mpsc::channel(WAITING);
        // Reading blocks, so it has a thread of its own. It ends, and closes the channel,
        // when the compositor goes away.
        std::thread::spawn(move || {
            let mut tell = Announced(tell);
            while queue.blocking_dispatch(&mut tell).is_ok() {}
        });
        Ok(Self {
            connection,
            handle,
            seat,
            notifier,
            announced,
            plan: Vec::new(),
            waiting: Vec::new(),
        })
    }

    /// Asks to be told of these steps. The same plan again changes nothing, so the time
    /// already idle is not forgotten.
    pub fn follow(&mut self, plan: Vec<IdleStep>) -> Result<(), Failure> {
        if plan == self.plan {
            return Ok(());
        }
        self.waiting.drain(..).for_each(|old| old.destroy());
        for step in &plan {
            let milliseconds = step.seconds.saturating_mul(1000);
            let notification = self.notifier.get_idle_notification(
                milliseconds,
                &self.seat,
                &self.handle,
                step.then,
            );
            self.waiting.push(notification);
        }
        self.plan = plan;
        self.connection.flush()?;
        Ok(())
    }

    /// The next thing the compositor says; `None` once it is gone.
    pub async fn due(&mut self) -> Option<Heard> {
        self.announced.recv().await
    }
}

impl Dispatch<ExtIdleNotificationV1, IdleThen> for Announced {
    fn event(
        announced: &mut Self,
        _: &ExtIdleNotificationV1,
        event: Event,
        then: &IdleThen,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let heard = match event {
            Event::Idled => Heard::Due(*then),
            // Only the dimming is undone by somebody coming back.
            Event::Resumed if *then == IdleThen::Dim => Heard::Active,
            _ => return,
        };
        // A full channel means the same steps are already waiting.
        let _ = announced.0.try_send(heard);
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Announced {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Announced: ignore WlSeat);
delegate_noop!(Announced: ExtIdleNotifierV1);

#[cfg(test)]
mod tests;
