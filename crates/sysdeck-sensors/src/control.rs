//! Holding a fan at a speed, through `sysdeck-fand`. The panel only knows this trait, so the
//! bus can be replaced by a fake in the tests.

use futures_util::future::BoxFuture;
use sysdeck_core::daemon::{release_fan, set_fan_speed};
use tokio::sync::OnceCell;
use zbus::{Connection, fdo};

pub trait FanControl: Send + Sync + 'static {
    /// Holds `fan` at `percent` for a lease; `interactive` lets polkit ask for a password.
    fn set(&self, fan: &str, percent: u8, interactive: bool) -> BoxFuture<'_, Result<(), String>>;
    /// Gives the fan back to the chip.
    fn release(&self, fan: &str) -> BoxFuture<'_, Result<(), String>>;
}

/// The service on the system bus. The connection is made the first time it is needed.
#[derive(Default)]
pub struct Bus {
    connection: OnceCell<Connection>,
}

impl Bus {
    async fn connection(&self) -> Result<&Connection, String> {
        self.connection
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| e.to_string())
    }
}

impl FanControl for Bus {
    fn set(&self, fan: &str, percent: u8, interactive: bool) -> BoxFuture<'_, Result<(), String>> {
        let fan = fan.to_owned();
        Box::pin(async move {
            let connection = self.connection().await?;
            set_fan_speed(connection, &fan, percent, interactive)
                .await
                .map_err(|e| describe(&e))
        })
    }

    fn release(&self, fan: &str) -> BoxFuture<'_, Result<(), String>> {
        let fan = fan.to_owned();
        Box::pin(async move {
            let connection = self.connection().await?;
            release_fan(connection, &fan)
                .await
                .map_err(|e| describe(&e))
        })
    }
}

/// The reason the service or polkit gave, or what is to be done when the service is not there.
pub fn describe(error: &zbus::Error) -> String {
    let missing = match error {
        zbus::Error::FDO(e) => matches!(
            **e,
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    };
    if missing {
        return "sysdeck-fand is not running (services.sysdeckd.fans.enable)".to_owned();
    }
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
