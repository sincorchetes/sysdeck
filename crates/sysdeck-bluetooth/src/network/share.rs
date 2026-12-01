//! Sharing this machine's connection with devices that connect over Bluetooth.

use super::*;

const BLUEZ: &str = "org.bluez";
const SERVER: &str = "org.bluez.NetworkServer1";
/// The profile of the connection that is shared.
const UUID: &str = "nap";
/// How the profile of the bridge is called, so it is found again and not made twice.
const BRIDGE_ID: &str = "sysdeck Bluetooth sharing";

impl Network<'_> {
    /// Starts sharing: the bridge is made and brought up, and BlueZ is told to put the
    /// devices that connect on it. `adapter` is the object path of a BlueZ adapter, which
    /// the caller has checked.
    pub async fn start_sharing(&self, adapter: &str) -> Result<(), String> {
        let profile = self
            .find_or_add("bridge", |s| id_of(s) == Some(BRIDGE_ID), bridge_profile)
            .await?;
        self.activate(&profile, "/").await?;
        self.wait_for_bridge().await?;
        self.register(adapter).await
    }

    /// Stops sharing: BlueZ stops taking devices and the bridge goes down. The profile of
    /// the bridge stays, so starting again is quick.
    pub async fn stop_sharing(&self, adapter: &str) -> Result<(), String> {
        // It may not be registered (BlueZ restarted): then there is nothing to undo.
        let _ = self.unregister(adapter).await;
        match self.device_named(BRIDGE).await {
            Some(device) => self.disconnect(&device).await,
            None => Ok(()),
        }
    }

    async fn wait_for_bridge(&self) -> Result<(), String> {
        for _ in 0..BRIDGE_TRIES {
            if self.device_named(BRIDGE).await.is_some() {
                return Ok(());
            }
            tokio::time::sleep(BRIDGE_WAIT).await;
        }
        Err(t!("bridge_not_up").into_owned())
    }

    async fn server(&self, adapter: &str) -> Result<Proxy<'_>, String> {
        Proxy::new(self.connection, BLUEZ, adapter.to_owned(), SERVER)
            .await
            .map_err(|e| describe(&e))
    }

    /// BlueZ already knowing the bridge is fine: it was registered before.
    async fn register(&self, adapter: &str) -> Result<(), String> {
        let server = self.server(adapter).await?;
        match server.call::<_, _, ()>("Register", &(UUID, BRIDGE)).await {
            Err(zbus::Error::MethodError(name, ..)) if name.ends_with(".AlreadyExists") => Ok(()),
            other => other.map_err(|e| describe(&e)),
        }
    }

    async fn unregister(&self, adapter: &str) -> Result<(), String> {
        let server = self.server(adapter).await?;
        server
            .call::<_, _, ()>("Unregister", &(UUID,))
            .await
            .map_err(|e| describe(&e))
    }
}

fn id_of(settings: &Settings) -> Option<&str> {
    settings
        .get("connection")?
        .get("id")?
        .downcast_ref::<&str>()
        .ok()
}

/// A bridge that hands out addresses and shares the connection (DHCP and NAT), and that
/// only goes up when it is asked to.
pub(super) fn bridge_profile() -> NewProfile {
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(BRIDGE_ID)),
                ("type", text("bridge")),
                ("interface-name", text(BRIDGE)),
                ("autoconnect", Variant::from(false)),
            ]),
        ),
        ("bridge", Section::from([("stp", Variant::from(false))])),
        ("ipv4", Section::from([("method", text("shared"))])),
        ("ipv6", Section::from([("method", text("ignore"))])),
    ])
}
