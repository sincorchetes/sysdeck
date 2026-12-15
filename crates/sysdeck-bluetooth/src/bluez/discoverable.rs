//! Letting other devices find this machine, for a limited time.

use super::{ADAPTER, Bluez, describe, object};

/// How long the machine stays findable when it is asked to be: two minutes.
pub const DISCOVERABLE_SECONDS: u32 = 120;

impl Bluez {
    /// Makes the adapter findable for [`DISCOVERABLE_SECONDS`], so it is never left that way:
    /// the time is set first, and BlueZ turns it off by itself when it ends.
    pub(super) async fn discoverable(&self, adapter: &str, on: bool) -> Result<(), String> {
        object(adapter)?;
        let proxy = self
            .proxy(adapter, ADAPTER)
            .await
            .map_err(|e| describe(&e))?;
        if on {
            proxy
                .set_property("DiscoverableTimeout", DISCOVERABLE_SECONDS)
                .await
                .map_err(|e| describe(&zbus::Error::from(e)))?;
        }
        proxy
            .set_property("Discoverable", on)
            .await
            .map_err(|e| describe(&zbus::Error::from(e)))
    }
}
