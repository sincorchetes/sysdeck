//! One job for each thing the ufw view asks for.

use sysdeck_core::{
    daemon::{add_ufw_rule, delete_ufw_rule, list_ufw_rules},
    dbus::{UnitAction, ZbusSystemd},
    ufw::NewRule,
};
use sysdeck_panel::Job;
use zbus::{Connection, fdo};

use crate::{ID, Message};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    List,
    Add(NewRule),
    Delete(String),
    /// Restarts `ufw.service`, which reads every rule file again. systemd asks polkit itself.
    Reload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Denied,
    /// `sysdeck-ufwd` is not installed.
    Unavailable,
    Other(String),
}

#[derive(Debug)]
pub enum Answer {
    Rules {
        /// Whether a change was asked for, not only a reading.
        changed: bool,
        result: Result<Vec<String>, Failure>,
    },
    Reloaded(Result<(), Failure>),
}

fn failure(error: zbus::Error) -> Failure {
    match &error {
        zbus::Error::FDO(e) => match &**e {
            fdo::Error::AccessDenied(_) => Failure::Denied,
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => Failure::Unavailable,
            other => Failure::Other(other.to_string()),
        },
        zbus::Error::MethodError(name, text, _) => match name.as_str() {
            "org.freedesktop.DBus.Error.AccessDenied" => Failure::Denied,
            "org.freedesktop.DBus.Error.ServiceUnknown" => Failure::Unavailable,
            _ => Failure::Other(text.clone().unwrap_or_else(|| name.to_string())),
        },
        _ => Failure::Other(error.to_string()),
    }
}

pub async fn answer(conn: &Connection, request: Request) -> Answer {
    let changed = request != Request::List;
    let result = match &request {
        Request::List => list_ufw_rules(conn, true).await,
        Request::Add(rule) => add_ufw_rule(conn, rule, true).await,
        Request::Delete(rule) => delete_ufw_rule(conn, rule, true).await,
        Request::Reload => {
            let done = ZbusSystemd::new(conn.clone())
                .control("ufw.service", UnitAction::Restart, true)
                .await;
            return Answer::Reloaded(done.map_err(|e| Failure::Other(e.to_string())));
        }
    };
    Answer::Rules {
        changed,
        result: result.map_err(failure),
    }
}

pub fn job(request: Request) -> Job {
    Job::new(ID, |out| async move {
        let answer = match Connection::system().await {
            Ok(conn) => answer(&conn, request).await,
            Err(e) => Answer::Rules {
                changed: request != Request::List,
                result: Err(Failure::Other(e.to_string())),
            },
        };
        out.send(Message::Ufw(answer)).await;
    })
}
