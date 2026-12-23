//! The key of the Bluetooth radio of the desktop: the adapter read and switched with no screen,
//! as the panel does it, straight to BlueZ.

use zbus::Connection;

use crate::bluez::{Bluez, Command, Failure};

async fn bluez() -> Result<Bluez, String> {
    let system = Connection::system().await.map_err(|e| e.to_string())?;
    Ok(Bluez::new(system))
}

/// Whether the adapter is on now. `None` if there is no adapter, or BlueZ is not running: there
/// is no radio to switch.
pub async fn enabled() -> Result<Option<bool>, String> {
    read(&bluez().await?).await
}

/// Switches the adapter and says what it is afterwards, or `None` if there is none.
pub async fn set(on: bool) -> Result<Option<bool>, String> {
    switch(&bluez().await?, on).await
}

async fn read(bluez: &Bluez) -> Result<Option<bool>, String> {
    match bluez.snapshot().await {
        Ok(snapshot) => Ok(snapshot.adapter.map(|adapter| adapter.powered)),
        Err(Failure::Unavailable) => Ok(None),
        Err(Failure::Other(why)) => Err(why),
    }
}

async fn switch(bluez: &Bluez, on: bool) -> Result<Option<bool>, String> {
    let adapter = match bluez.snapshot().await {
        Ok(snapshot) => snapshot.adapter,
        Err(Failure::Unavailable) => None,
        Err(Failure::Other(why)) => return Err(why),
    };
    let Some(adapter) = adapter else {
        return Ok(None);
    };
    bluez
        .run(&Command::Power {
            adapter: adapter.path,
            on,
        })
        .await?;
    read(bluez).await
}

#[cfg(test)]
mod tests;
