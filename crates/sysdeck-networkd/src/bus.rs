//! The conversation with `systemd-networkd`.
//!
//! A call to a name nobody owns could start the service, and `networkd` must not be started
//! on a machine whose network another program runs: it is first asked whether it is there.

use sysdeck_panel::Job;
use zbus::{Connection, Proxy, fdo, names::BusName, proxy::MethodFlags};

use crate::{
    ID,
    model::{self, Link},
};

const SERVICE: &str = "org.freedesktop.network1";
const PATH: &str = "/org/freedesktop/network1";
const MANAGER: &str = "org.freedesktop.network1.Manager";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Applies the files again to one interface.
    Reconfigure(i32),
    /// Asks for the DHCP lease again.
    Renew(i32),
    /// Reads the files again.
    Reload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `networkd` is not what runs the network here.
    NotRunning,
    Other(String),
}

#[derive(Debug)]
pub struct Reading {
    pub links: Result<Vec<Link>, Failure>,
    /// How an action went, when there was one.
    pub done: Option<Result<(), String>>,
}

fn reason(error: impl std::fmt::Display) -> String {
    error
        .to_string()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

async fn manager(conn: &Connection) -> Result<Proxy<'static>, Failure> {
    let other = |e: zbus::Error| Failure::Other(reason(e));
    let bus = fdo::DBusProxy::new(conn).await.map_err(other)?;
    let name = BusName::try_from(SERVICE).map_err(|e| Failure::Other(reason(e)))?;
    let running = bus
        .name_has_owner(name)
        .await
        .map_err(|e| Failure::Other(reason(e)))?;
    if !running {
        return Err(Failure::NotRunning);
    }
    Proxy::new(conn, SERVICE, PATH, MANAGER)
        .await
        .map_err(other)
}

pub async fn links(conn: &Connection) -> Result<Vec<Link>, Failure> {
    let json: String = manager(conn)
        .await?
        .call("Describe", &())
        .await
        .map_err(|e| Failure::Other(reason(e)))?;
    model::links(&json).ok_or_else(|| Failure::Other("an answer that cannot be read".into()))
}

/// Asked from a key press, so polkit may prompt.
pub async fn act(conn: &Connection, action: Action) -> Result<(), String> {
    let manager = manager(conn).await.map_err(|e| format!("{e:?}"))?;
    let flags = MethodFlags::ALLOW_INTERACTIVE_AUTH;
    let done = match action {
        Action::Reconfigure(index) => {
            manager
                .call_with_flags::<_, _, ()>("ReconfigureLink", flags, &(index,))
                .await
        }
        Action::Renew(index) => {
            manager
                .call_with_flags::<_, _, ()>("RenewLink", flags, &(index,))
                .await
        }
        Action::Reload => {
            manager
                .call_with_flags::<_, _, ()>("Reload", flags, &())
                .await
        }
    };
    done.map(|_| ()).map_err(reason)
}

async fn read(conn: &Connection, action: Option<Action>) -> Reading {
    let done = match action {
        Some(action) => Some(act(conn, action).await),
        None => None,
    };
    Reading {
        links: links(conn).await,
        done,
    }
}

pub fn job(action: Option<Action>) -> Job {
    Job::new(ID, move |out| async move {
        let reading = match Connection::system().await {
            Ok(conn) => read(&conn, action).await,
            Err(e) => Reading {
                links: Err(Failure::Other(reason(e))),
                done: None,
            },
        };
        out.send(reading).await;
    })
}

#[cfg(test)]
mod tests;
