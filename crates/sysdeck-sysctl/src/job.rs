//! The background work of the panel. Applying is the only part that needs the services; it is
//! asked from a key press, so polkit may ask for the password.

use std::path::{Path, PathBuf};

use rust_i18n::t;
use sysdeck_core::{
    daemon::write_sysctl,
    dbus::{UnitAction, ZbusSystemd},
    grant,
    sysctl::{Settings, builtin, profiles::BUILTIN},
};
use sysdeck_panel::Job;
use zbus::Connection;

use crate::{
    ID,
    machine::{self, Machine},
    store::{Listed, Seen, Store},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Load,
    /// No settings empties sysdeck's file.
    Apply(String, Settings),
    Create(String, Settings),
    /// Over the profile as it was listed.
    Save(String, Settings, Option<Seen>),
    Delete(String, Option<Seen>),
    Import(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// One that comes with sysdeck, which cannot be changed.
    pub builtin: bool,
    pub settings: Settings,
    /// What the file held when it was read; none for one that comes with sysdeck.
    pub seen: Option<Seen>,
}

#[derive(Debug, Default)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub machine: Machine,
    /// How the request that led to this reading went.
    pub note: Option<String>,
}

pub fn profiles(store: Option<&Store>) -> Vec<Profile> {
    let shipped = BUILTIN.iter().filter_map(|(name, _)| {
        Some(Profile {
            name: (*name).to_owned(),
            builtin: true,
            settings: builtin(name)?,
            seen: None,
        })
    });
    let own = store.map(Store::list).unwrap_or_default();
    shipped
        .chain(own.into_iter().map(
            |Listed {
                 name,
                 settings,
                 seen,
             }| Profile {
                name,
                builtin: false,
                settings,
                seen: Some(seen),
            },
        ))
        .collect()
}

fn failed(reason: impl std::fmt::Display) -> String {
    t!("failed", reason = reason.to_string()).into_owned()
}

/// What a change to the user's files says when it is done.
fn stored(store: Option<&Store>, request: &Request) -> Option<String> {
    let Some(store) = store else {
        return Some(failed(t!("no_home")));
    };
    let result = match request {
        Request::Create(name, settings) => store.create(name, settings),
        Request::Save(name, settings, seen) => store.save(name, settings, seen.as_ref()),
        Request::Delete(name, seen) => store.delete(name, seen.as_ref()),
        Request::Import(path) => {
            return Some(match store.import(path) {
                Ok((name, parsed)) if parsed.left_out.is_empty() => {
                    t!("imported", name = name).into_owned()
                }
                Ok((name, parsed)) => {
                    let keys = parsed.left_out.iter().take(3).cloned().collect::<Vec<_>>();
                    let (count, keys) = (parsed.left_out.len(), keys.join(", "));
                    t!("imported_partly", name = name, count = count, keys = keys).into_owned()
                }
                Err(e) => failed(e),
            });
        }
        Request::Load | Request::Apply(..) => return None,
    };
    Some(result.map_or_else(failed, |()| t!("done").into_owned()))
}

/// What the service answered: that it was not given its file, with the command that gives it, or
/// its own words.
fn not_written(error: &zbus::Error) -> String {
    if grant::SYSCTL.is_refusal(error) {
        return t!("not_granted", command = grant::SYSCTL.command()).into_owned();
    }
    failed(error)
}

/// Writes the file and has systemd apply it.
pub async fn apply(conn: &Connection, name: &str, settings: &Settings) -> String {
    if let Err(e) = write_sysctl(conn, name, settings, true).await {
        return not_written(&e);
    }
    let restart = ZbusSystemd::new(conn.clone())
        .control("systemd-sysctl.service", UnitAction::Restart, true)
        .await;
    match restart {
        Ok(()) if settings.is_empty() => t!("cleared").into_owned(),
        Ok(()) => t!("applied", name = name).into_owned(),
        Err(e) => t!("saved_not_applied", reason = e.to_string()).into_owned(),
    }
}

async fn run(request: Request) -> Snapshot {
    let note = match &request {
        Request::Apply(name, settings) => Some(match Connection::system().await {
            Ok(conn) => apply(&conn, name, settings).await,
            Err(e) => failed(e),
        }),
        _ => None,
    };
    let read = tokio::task::spawn_blocking(move || {
        let store = Store::of_user();
        let note = note.or_else(|| match request {
            Request::Load => None,
            other => stored(store.as_ref(), &other),
        });
        Snapshot {
            profiles: profiles(store.as_ref()),
            machine: machine::read(Path::new("/")),
            note,
        }
    });
    read.await.unwrap_or_default()
}

pub fn job(request: Request) -> Job {
    Job::new(ID, |out| async move {
        out.send(run(request).await).await;
    })
}

#[cfg(test)]
mod tests {
    use zbus::fdo;

    use super::*;

    #[test]
    fn a_service_that_was_not_given_its_file_is_said_with_the_command_in_both_languages() {
        let refused = zbus::Error::from(grant::SYSCTL.refused());
        assert_eq!(
            not_written(&refused),
            "sysdeck-sysctld has not been given its file of kernel settings. As root, run: \
             sysdeck-grant enable sysctld"
        );
        let spanish = t!("not_granted", locale = "es-ES", command = "sysdeck-grant x");
        assert_eq!(
            spanish,
            "A sysdeck-sysctld no se le ha dado su archivo de ajustes del kernel. Como root, \
             ejecuta: sysdeck-grant x"
        );
    }

    #[test]
    fn any_other_answer_of_the_service_keeps_its_words() {
        let of_another = zbus::Error::from(grant::LOGIND.refused());
        assert!(!not_written(&of_another).contains("sysdeck-sysctld has not been given"));
        let denied = zbus::Error::FDO(Box::new(fdo::Error::AccessDenied("not allowed".into())));
        assert_eq!(not_written(&denied), failed(&denied));
        assert!(not_written(&denied).contains("not allowed"));
    }
}
