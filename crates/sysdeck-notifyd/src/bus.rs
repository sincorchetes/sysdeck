//! `org.freedesktop.Notifications` on the session bus, as any program speaks it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use futures_lite::future::block_on;
use sysdeck_wayland::reexports::calloop::channel::Sender;
use zbus::fdo::RequestNameFlags;
use zbus::message::Header;
use zbus::{Connection, OwnedVariant, interface};

use crate::notice::{Notice, Timing, notice};
use crate::owners::Owners;
use crate::store::Why;

pub const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// Ids a program chose below this are its own; ours start here.
const FIRST_ID: u32 = 1;

/// What the bus asks of the screen.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Show(u32, Box<Notice>),
    Close(u32),
}

/// What the screen has to say back to the programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Closed(u32, Why),
    /// With what lets its program come forward, where the compositor gives such a thing.
    Clicked(u32, Option<String>),
}

struct Service {
    tell: Mutex<Sender<Request>>,
    next: AtomicU32,
    /// Which connection each notification is of (`owners.rs`).
    owners: Arc<Mutex<Owners>>,
}

fn sender_of(header: &Header<'_>) -> String {
    header
        .sender()
        .map(|sender| sender.to_string())
        .unwrap_or_default()
}

impl Service {
    fn ask(&self, request: Request) {
        // Only fails when the screen is gone, and then so are we.
        if let Ok(tell) = self.tell.lock() {
            let _ = tell.send(request);
        }
    }
}

#[interface(name = "org.freedesktop.Notifications")]
impl Service {
    /// Plain text only: no markup and no pictures. Of the actions there is the one of clicking
    /// the notification; programs do not offer even that unless `actions` is said.
    fn get_capabilities(&self) -> Vec<String> {
        vec!["body".to_owned(), "actions".to_owned()]
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        let text = |t: &str| t.to_owned();
        (
            text("sysdeck-notifyd"),
            text("sysdeck"),
            text(env!("CARGO_PKG_VERSION")),
            text("1.2"),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
        #[zbus(header)] header: Header<'_>,
    ) -> u32 {
        let sender = sender_of(&header);
        let id = self
            .owners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&sender, replaces_id, || {
                self.next.fetch_add(1, Ordering::Relaxed)
            });
        let timing = Timing::of_user();
        let shown = notice(
            &app_name,
            &summary,
            &body,
            &actions,
            &hints,
            expire_timeout,
            timing,
        );
        self.ask(Request::Show(id, Box::new(shown)));
        id
    }

    /// Closes a notification of the caller's; one of another program is not its to close.
    fn close_notification(&self, id: u32, #[zbus(header)] header: Header<'_>) {
        let owners = self.owners.lock().unwrap_or_else(PoisonError::into_inner);
        if owners.is_of(id, &sender_of(&header)) {
            drop(owners);
            self.ask(Request::Close(id));
        }
    }
}

/// Takes the name on the bus. Fails if another program already shows the notifications.
/// `owners` is shared with what tells the programs how their notifications ended.
pub async fn serve(
    connection: &Connection,
    tell: Sender<Request>,
    owners: Arc<Mutex<Owners>>,
) -> zbus::Result<()> {
    let service = Service {
        tell: Mutex::new(tell),
        next: AtomicU32::new(FIRST_ID),
        owners,
    };
    connection.object_server().at(PATH, service).await?;
    // Not waiting in line, and not letting another take it from us.
    connection
        .request_name_with_flags(NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await?;
    Ok(())
}

/// Tells the programs, on a thread of its own, until there is nothing more to tell: each is
/// told of its own notifications only.
pub fn report(connection: Connection, outcomes: Receiver<Outcome>, owners: Arc<Mutex<Owners>>) {
    thread::spawn(move || {
        for outcome in outcomes {
            let id = match outcome {
                Outcome::Closed(id, _) | Outcome::Clicked(id, _) => id,
            };
            let mut known = owners.lock().unwrap_or_else(PoisonError::into_inner);
            let to = known.of(id).map(str::to_owned);
            if matches!(outcome, Outcome::Closed(..)) {
                known.forget(id);
            }
            drop(known);
            if let Err(error) = block_on(emit(&connection, to.as_deref(), outcome)) {
                eprintln!("sysdeck-notifyd: {error}");
            }
        }
    });
}

/// Says how `outcome` went, to `to`, the connection that showed it; to everybody if it is not
/// known (a notification older than what is kept).
async fn emit(connection: &Connection, to: Option<&str>, outcome: Outcome) -> zbus::Result<()> {
    match outcome {
        Outcome::Closed(id, why) => {
            let body = (id, why as u32);
            connection
                .emit_signal(to, PATH, NAME, "NotificationClosed", &body)
                .await
        }
        Outcome::Clicked(id, token) => {
            // Before the action, so the program has it when it acts.
            if let Some(token) = token {
                let body = (id, token);
                connection
                    .emit_signal(to, PATH, NAME, "ActivationToken", &body)
                    .await?;
            }
            let body = (id, "default");
            connection
                .emit_signal(to, PATH, NAME, "ActionInvoked", &body)
                .await
        }
    }
}

#[cfg(test)]
mod tests;
