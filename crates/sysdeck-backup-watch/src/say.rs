//! Telling the user: a notification on the session bus, which `sysdeck-notifyd` shows as any program
//! speaks it. Without a bus or a daemon there is nobody to tell, and it is not an error worth more
//! than a line.

use std::collections::HashMap;

use futures_util::future::BoxFuture;
use zbus::{Connection, Proxy, Variant};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// How long a notice stays, in milliseconds, when the daemon leaves it to the program.
const SHOWN_FOR: i32 = 10_000;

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
                "sysdeck-backup-watch",
                0u32,
                "",
                summary,
                body,
                Vec::<&str>::new(),
                hints,
                SHOWN_FOR,
            );
            if let Err(error) = proxy.call_method("Notify", &call).await {
                eprintln!("sysdeck-backup-watch: could not tell: {error}");
            }
        })
    }
}
