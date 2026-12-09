//! Changing SELinux, through `sysdeck-selinuxd`. The panel only knows this trait, so the service
//! can be replaced by a fake in the tests.

use std::{future::Future, pin::Pin};

use sysdeck_core::daemon::{set_selinux_boolean, set_selinux_mode};
use zbus::Connection;

pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

pub trait Switch: Send + Sync + 'static {
    /// Has SELinux enforce (or only log) until the next boot. `seen` is the mode the user was
    /// looking at, which the service checks again before it writes.
    fn set(&self, enforcing: bool, seen: bool) -> Answer<'_>;
    /// Turns a boolean of the policy on or off until the next boot; `seen` is the value the user
    /// was looking at.
    fn set_boolean<'a>(&'a self, name: &'a str, value: bool, seen: bool) -> Answer<'a>;
}

/// The service on the system bus. It is asked from a key press, so polkit may ask for the password.
pub struct Bus;

impl Switch for Bus {
    fn set(&self, enforcing: bool, seen: bool) -> Answer<'_> {
        Box::pin(async move {
            let connection = connect().await?;
            set_selinux_mode(&connection, enforcing, seen, true)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn set_boolean<'a>(&'a self, name: &'a str, value: bool, seen: bool) -> Answer<'a> {
        Box::pin(async move {
            let connection = connect().await?;
            set_selinux_boolean(&connection, name, value, seen, true)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

async fn connect() -> Result<Connection, String> {
    Connection::system().await.map_err(|e| e.to_string())
}
