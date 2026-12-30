//! Pairing: the agent that BlueZ asks while it lasts, and only while it lasts.

use std::{
    sync::{Arc, PoisonError},
    time::Duration,
};

use rust_i18n::t;
use sysdeck_panel::Outbox;
use tokio::time::timeout;
use zbus::ObjectPath;

use super::{Bluez, DEVICE, PAIRING_TIME, describe, object, stale};
use crate::agent::{self, Agent};

const MANAGER: &str = "org.bluez.AgentManager1";

impl Bluez {
    /// Starts serving the agent on this connection. Nothing reaches it until BlueZ is told
    /// about it, which happens when a pairing starts.
    pub async fn serve_agent(&self, out: Outbox) -> zbus::Result<()> {
        let server = self.connection.object_server();
        let agent = Agent::new(out, Arc::clone(&self.pairing));
        server.at(agent::PATH, agent).await.map(|_| ())
    }

    pub(super) async fn pair(&self, device: &str) -> Result<(), String> {
        self.pair_within(device, PAIRING_TIME).await
    }

    /// The agent answers questions about `device` only while the pairing lasts, and BlueZ is
    /// told to forget it afterwards (finding A-60 of the audit of 2026-12-29).
    pub(super) async fn pair_within(&self, device: &str, limit: Duration) -> Result<(), String> {
        object(device)?;
        self.set_pairing(Some(device));
        let paired = self.pair_with_agent(device, limit).await;
        self.set_pairing(None);
        self.unregister_agent().await;
        paired
    }

    pub(super) fn set_pairing(&self, device: Option<&str>) {
        *self.pairing.lock().unwrap_or_else(PoisonError::into_inner) = device.map(str::to_owned);
    }

    async fn pair_with_agent(&self, device: &str, limit: Duration) -> Result<(), String> {
        self.register_agent().await?;
        let proxy = self.proxy(device, DEVICE).await.map_err(|e| describe(&e))?;
        let pairing = proxy.call::<_, _, ()>("Pair", &());
        match timeout(limit, pairing).await {
            Ok(Err(e)) if stale::is_stale_bond(&e) => {
                return Err(self.drop_stale_bond(device).await);
            }
            Ok(result) => result.map_err(|e| describe(&e))?,
            Err(_) => {
                let _ = proxy.call::<_, _, ()>("CancelPairing", &()).await;
                return Err(t!("pairing_timed_out").into_owned());
            }
        }
        // Paired is what was asked for; a device that cannot be trusted is still paired.
        let _ = self.set(device, DEVICE, "Trusted", true).await;
        Ok(())
    }

    /// Tells BlueZ about the agent, so that it asks it, and not another, to carry out the
    /// pairing this program starts. Done for each pairing, since it is forgotten after it,
    /// and BlueZ saying it already knows ours is fine.
    async fn register_agent(&self) -> Result<(), String> {
        let path = ObjectPath::try_from(agent::PATH).map_err(|e| e.to_string())?;
        let manager = self
            .proxy("/org/bluez", MANAGER)
            .await
            .map_err(|e| describe(&e))?;
        let registered = manager
            .call::<_, _, ()>("RegisterAgent", &(path, agent::CAPABILITY))
            .await;
        match registered {
            Ok(()) => Ok(()),
            Err(zbus::Error::MethodError(name, ..)) if name.ends_with(".AlreadyExists") => Ok(()),
            Err(e) => Err(describe(&e)),
        }
    }

    /// BlueZ forgets the agent: it asks nothing more until the next pairing. That it did not
    /// know it is fine.
    async fn unregister_agent(&self) {
        let Ok(path) = ObjectPath::try_from(agent::PATH) else {
            return;
        };
        if let Ok(manager) = self.proxy("/org/bluez", MANAGER).await {
            let _ = manager.call::<_, _, ()>("UnregisterAgent", &(path,)).await;
        }
    }
}
