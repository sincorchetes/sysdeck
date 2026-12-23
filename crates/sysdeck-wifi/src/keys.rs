//! The key of the Wi-Fi radio of the desktop: the radio read and switched with no screen, as
//! the panel does it, straight to NetworkManager, which asks polkit itself.

use zbus::Connection;

use crate::nm::NetworkManager;

async fn manager() -> Result<NetworkManager, String> {
    let system = Connection::system().await.map_err(|e| e.to_string())?;
    Ok(NetworkManager::new(system))
}

/// Whether the radio is on now.
pub async fn enabled() -> Result<bool, String> {
    manager().await?.radio_enabled().await
}

/// Switches the radio and says what it is afterwards: a switch of the hardware that is off keeps
/// it off, and the user is told what is true, not what was asked.
pub async fn set(on: bool) -> Result<bool, String> {
    switch(&manager().await?, on).await
}

async fn switch(manager: &NetworkManager, on: bool) -> Result<bool, String> {
    manager.radio(on).await?;
    manager.radio_enabled().await
}

#[cfg(test)]
mod tests;
