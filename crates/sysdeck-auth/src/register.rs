//! Telling polkit that this process is the authentication agent of its session.
//!
//! The agent registers for its own process (polkit finds the session from it), so it
//! needs no session id from the environment.

use std::{collections::HashMap, fs};

use sysdeck_core::host::process::parse;
use zbus::{Connection, Variant};

use crate::agent::AGENT_PATH;

/// A polkit subject: its kind and the details that name it.
type Subject<'a> = (&'a str, HashMap<&'a str, Variant<'a>>);

#[zbus::proxy(
    interface = "org.freedesktop.PolicyKit1.Authority",
    default_service = "org.freedesktop.PolicyKit1",
    default_path = "/org/freedesktop/PolicyKit1/Authority"
)]
trait Authority {
    fn register_authentication_agent(
        &self,
        subject: Subject<'_>,
        locale: &str,
        object_path: &str,
    ) -> zbus::Result<()>;

    fn unregister_authentication_agent(
        &self,
        subject: Subject<'_>,
        object_path: &str,
    ) -> zbus::Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterError {
    /// Another agent (a desktop one) already serves this session; polkit will use it.
    AlreadyRegistered(String),
    Failed(String),
}

/// Registers the agent served at [`AGENT_PATH`] on `conn`; `locale` is what polkit
/// uses to translate the messages it sends.
pub async fn register(conn: &Connection, locale: &str) -> Result<(), RegisterError> {
    let subject = own_process().map_err(RegisterError::Failed)?;
    authority(conn)
        .await?
        .register_authentication_agent(subject, locale, AGENT_PATH)
        .await
        .map_err(|error| classify(&error.to_string()))
}

/// Registers the agent for a whole session of logind (`XDG_SESSION_ID`): what the agent of a
/// desktop does, so that any program of the session is asked through it.
pub async fn register_session(
    conn: &Connection,
    locale: &str,
    session: &str,
) -> Result<(), RegisterError> {
    authority(conn)
        .await?
        .register_authentication_agent(of_session(session), locale, AGENT_PATH)
        .await
        .map_err(|error| classify(&error.to_string()))
}

fn of_session(id: &str) -> Subject<'_> {
    (
        "unix-session",
        HashMap::from([("session-id", Variant::from(id))]),
    )
}

/// Withdraws the registration, for a clean exit; polkit also forgets an agent whose
/// connection closes.
pub async fn unregister(conn: &Connection) -> Result<(), RegisterError> {
    let subject = own_process().map_err(RegisterError::Failed)?;
    authority(conn)
        .await?
        .unregister_authentication_agent(subject, AGENT_PATH)
        .await
        .map_err(|error| RegisterError::Failed(error.to_string()))
}

async fn authority(conn: &Connection) -> Result<AuthorityProxy<'_>, RegisterError> {
    AuthorityProxy::new(conn)
        .await
        .map_err(|error| RegisterError::Failed(error.to_string()))
}

/// This process as a polkit subject: its pid and the time it started (pids are reused,
/// so polkit wants both), as `/proc/<pid>/stat` gives them.
fn own_process() -> Result<Subject<'static>, String> {
    let stat = fs::read_to_string("/proc/self/stat").map_err(|e| e.to_string())?;
    let start = parse::stat(&stat)?.start_ticks;
    Ok(subject(std::process::id(), start))
}

fn subject(pid: u32, start_time: u64) -> Subject<'static> {
    (
        "unix-process",
        HashMap::from([
            ("pid", Variant::from(pid)),
            ("start-time", Variant::from(start_time)),
        ]),
    )
}

/// polkit answers a second agent for the same subject with "An authentication agent
/// already exists for the given subject".
fn classify(message: &str) -> RegisterError {
    if message.to_lowercase().contains("already exists") {
        RegisterError::AlreadyRegistered(message.to_owned())
    } else {
        RegisterError::Failed(message.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subject_names_the_process_by_pid_and_start_time() {
        let (kind, details) = subject(42, 9000);
        assert_eq!(kind, "unix-process");
        assert_eq!(
            u32::try_from(details["pid"].try_clone().unwrap()).unwrap(),
            42
        );
        assert_eq!(
            u64::try_from(details["start-time"].try_clone().unwrap()).unwrap(),
            9000
        );
        assert_eq!(details.len(), 2);
    }

    #[test]
    fn the_subject_of_a_session_names_it_by_its_id() {
        let (kind, details) = of_session("3");
        assert_eq!(kind, "unix-session");
        let id = details["session-id"].try_clone().unwrap();
        assert_eq!(String::try_from(id).unwrap(), "3");
        assert_eq!(details.len(), 1);
    }

    #[test]
    fn our_own_process_has_our_pid_and_a_start_time() {
        let (kind, details) = own_process().unwrap();
        assert_eq!(kind, "unix-process");
        assert_eq!(
            u32::try_from(details["pid"].try_clone().unwrap()).unwrap(),
            std::process::id()
        );
        let start = u64::try_from(details["start-time"].try_clone().unwrap()).unwrap();
        assert!(start > 0);
    }

    #[test]
    fn a_second_agent_is_told_apart_from_other_failures() {
        let taken = classify("An authentication agent already exists for the given subject");
        assert!(matches!(taken, RegisterError::AlreadyRegistered(_)));
        assert!(matches!(classify("boom"), RegisterError::Failed(m) if m == "boom"));
    }
}
