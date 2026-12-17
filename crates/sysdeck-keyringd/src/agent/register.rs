//! Telling NetworkManager about the agent, and again whenever NetworkManager comes back: an
//! agent that registered with a NetworkManager that then restarted is not known to the new one.

use futures_util::StreamExt;
use zbus::{Connection, Proxy, fdo};

use super::IDENTIFIER;

const SERVICE: &str = "org.freedesktop.NetworkManager";
const MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
const MANAGER: &str = "org.freedesktop.NetworkManager.AgentManager";
/// The agent can take the hints a VPN plugin sends along with its request.
const CAPABILITY_VPN_HINTS: u32 = 1;

/// Registers now, if NetworkManager is there, and every time it appears. Returns only if the
/// bus goes.
pub async fn keep_registered(system: &Connection) -> zbus::Result<()> {
    let bus = fdo::DBusProxy::new(system).await?;
    let mut owners = bus.receive_name_owner_changed().await?;
    if bus.name_has_owner(SERVICE.try_into()?).await? {
        report(register(system).await);
    }
    while let Some(change) = owners.next().await {
        let args = change.args()?;
        if args.name.as_str() == SERVICE && args.new_owner.is_some() {
            report(register(system).await);
        }
    }
    Ok(())
}

fn report(result: zbus::Result<()>) {
    if let Err(error) = result {
        eprintln!("sysdeck-keyringd: NetworkManager was not told about the agent: {error}");
    }
}

/// Tells NetworkManager about the agent, asking for the hints of VPN plugins and, for a
/// NetworkManager that does not know them, without.
pub async fn register(system: &Connection) -> zbus::Result<()> {
    let manager = Proxy::new(system, SERVICE, MANAGER_PATH, MANAGER).await?;
    let with = manager
        .call::<_, _, ()>(
            "RegisterWithCapabilities",
            &(IDENTIFIER, CAPABILITY_VPN_HINTS),
        )
        .await;
    let unknown = match &with {
        Err(zbus::Error::MethodError(name, ..)) => name.ends_with(".UnknownMethod"),
        Err(zbus::Error::FDO(error)) => matches!(**error, fdo::Error::UnknownMethod(_)),
        _ => false,
    };
    if unknown {
        return manager.call::<_, _, ()>("Register", &(IDENTIFIER,)).await;
    }
    with
}

#[cfg(test)]
mod tests;
