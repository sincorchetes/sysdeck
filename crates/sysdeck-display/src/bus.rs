//! The conversation with `systemd-logind`, which sets the brightness of the lights of the machine
//! for the session of the user.
//!
//! sysdeck never writes to `/sys` for this: `SetBrightness` of the session (`/org/freedesktop/login1/
//! session/auto` is the session of whoever calls) is how a program without privileges changes a
//! backlight, and logind checks the name and the value again. It asks polkit by itself if it must,
//! and the call carries the flag that lets it, as it only comes from a key press.

use zbus::{Connection, DBusError, Proxy, proxy::MethodFlags};

use crate::{
    model::{Device, Subsystem},
    read::plain,
};

const SERVICE: &str = "org.freedesktop.login1";
const SESSION: &str = "/org/freedesktop/login1/session/auto";
const INTERFACE: &str = "org.freedesktop.login1.Session";

/// What the user can ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Read the lights again.
    Refresh,
    /// Set a light to a value of its range.
    Set {
        subsystem: Subsystem,
        name: String,
        value: u32,
    },
}

impl Command {
    /// Whether the lights are read again once it is done.
    pub fn rereads(&self) -> bool {
        matches!(self, Command::Set { .. })
    }
}

#[derive(Clone)]
pub struct Logind {
    connection: Connection,
}

impl Logind {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command, lights: &[Device]) -> Result<(), String> {
        let Command::Set {
            subsystem,
            name,
            value,
        } = command
        else {
            return Ok(());
        };
        // Only a light that was read, with a value inside its range, is asked for.
        let light = lights
            .iter()
            .find(|l| l.subsystem == *subsystem && &l.name == name && plain(name))
            .ok_or_else(|| "that light is not here any more".to_owned())?;
        if *value > light.max || *value < light.minimum() {
            return Err("that brightness is out of range".to_owned());
        }
        let proxy = Proxy::new(&self.connection, SERVICE, SESSION, INTERFACE)
            .await
            .map_err(|e| describe(&e))?;
        let body = (subsystem.word(), name.as_str(), *value);
        proxy
            .call_with_flags::<_, _, ()>(
                "SetBrightness",
                MethodFlags::ALLOW_INTERACTIVE_AUTH,
                &body,
            )
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }
}

/// The reason `systemd-logind` or polkit gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    let cut = |text: &str| {
        text.chars()
            .take(200)
            .filter(|c| !c.is_control())
            .collect::<String>()
    };
    match error {
        zbus::Error::MethodError(name, message, _) => match message {
            Some(text) if !text.is_empty() => cut(text),
            _ => name.rsplit('.').next().unwrap_or(name.as_str()).to_owned(),
        },
        zbus::Error::FDO(e) => match e.description() {
            Some(reason) if !reason.is_empty() => cut(reason),
            _ => e.name().rsplit('.').next().unwrap_or_default().to_owned(),
        },
        other => cut(&other.to_string()),
    }
}

#[cfg(test)]
mod tests;
