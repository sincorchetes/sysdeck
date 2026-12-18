//! Telling the user: a notification on the session bus, which `sysdeck-notifyd` shows as any
//! program speaks it. Without a bus or a daemon there is nobody to tell, and it is not an error
//! worth more than a line.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use futures_util::future::BoxFuture;
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::{Connection, Proxy, Variant};

use crate::{
    notices::Notices,
    settings::Titles,
    state::{Change, State},
    words::text,
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// How long a notice stays, in milliseconds, when the daemon leaves it to the program.
const SHOWN_FOR: i32 = 8000;

pub trait Say: Send + Sync {
    fn say<'a>(&'a self, summary: &'a str, body: &'a str) -> BoxFuture<'a, ()>;
}

pub struct OnBus(pub Connection);

impl Say for OnBus {
    fn say<'a>(&'a self, summary: &'a str, body: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Ok(proxy) = Proxy::new(&self.0, NAME, PATH, NAME).await else {
                return;
            };
            let hints: HashMap<&str, Variant<'_>> = HashMap::new();
            let call = (
                "sysdeck-printingd",
                0u32,
                "",
                summary,
                body,
                Vec::<&str>::new(),
                hints,
                SHOWN_FOR,
            );
            if let Err(error) = proxy.call_method("Notify", &call).await {
                eprintln!("sysdeck-printingd: could not tell: {error}");
            }
        })
    }
}

/// Tells what each change makes worth telling, for as long as the changes come.
pub async fn run(
    state: Arc<Mutex<State>>,
    mut changes: UnboundedReceiver<Change>,
    say: Arc<dyn Say>,
    titles: Titles,
) {
    let mut notices = Notices::default();
    while changes.recv().await.is_some() {
        let (jobs, printers, reachable) = {
            let state = state.lock().unwrap_or_else(PoisonError::into_inner);
            (state.list_jobs(), state.list_printers(), state.status(0).0)
        };
        for notice in notices.observe(&jobs, &printers, reachable) {
            let (summary, body) = text(&notice, titles.shown());
            say.say(&summary, &body).await;
        }
    }
}

#[cfg(test)]
mod tests;
