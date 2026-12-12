//! Telling the user how it ended, as any program does: a notification, which `sysdeck-notifyd`
//! shows. Without a bus there is nobody to tell, and it is not an error.

use std::collections::HashMap;

use futures_lite::future::block_on;
use zbus::{Connection, Variant};

const NAME: &str = "org.freedesktop.Notifications";

pub fn tell(summary: &str, body: &str) {
    let sent = block_on(async {
        let bus = Connection::session().await?;
        let hints: HashMap<&str, Variant<'_>> = HashMap::new();
        let message = (
            "sysdeck-record",
            0u32,
            "",
            summary,
            body,
            Vec::<&str>::new(),
            hints,
            8000i32,
        );
        bus.call_method(
            Some(NAME),
            "/org/freedesktop/Notifications",
            Some(NAME),
            "Notify",
            &message,
        )
        .await
        .map(|_| ())
    });
    if let Err(error) = sent {
        eprintln!("sysdeck-record: could not tell: {error}");
    }
}
