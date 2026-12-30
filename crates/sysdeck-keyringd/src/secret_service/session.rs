//! Sessions: what a program opens first, and names in each call that moves a secret. Only `plain`
//! exists, so a session carries no key; what it does is belong to one connection, which is the
//! only one that may use it.

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use zbus::{interface, message::Header, object_server::ObjectServer};

use super::{Context, error::Failure};
use crate::peer::Program;
use std::sync::Arc;

/// Most sessions a connection holds, a program holds through all its connections, and there
/// are. One program could fill the service by opening many connections (finding A-36 of the
/// audit of 2026-12-29): it is held to its own share.
pub const MOST_PER_CONNECTION: usize = 16;
pub const MOST_PER_PROGRAM: usize = 32;
pub const MOST: usize = 256;

#[derive(Default)]
pub struct Sessions {
    next: AtomicU64,
    /// Path of each session, the connection that owns it and the program it runs.
    owners: Mutex<HashMap<String, (String, Program)>>,
}

impl Sessions {
    /// A new session for `owner`, which runs `program`: its path, or `None` if the connection,
    /// the program or the service has too many.
    pub fn open(&self, owner: &str, program: &Program) -> Option<String> {
        let mut owners = self.owners.lock().unwrap_or_else(|p| p.into_inner());
        let held = owners.values().filter(|(held, _)| held == owner).count();
        let ran = owners.values().filter(|(_, ran)| ran == program).count();
        if held >= MOST_PER_CONNECTION || ran >= MOST_PER_PROGRAM || owners.len() >= MOST {
            return None;
        }
        let path = format!(
            "/org/freedesktop/secrets/session/s{}",
            self.next.fetch_add(1, Ordering::Relaxed)
        );
        owners.insert(path.clone(), (owner.to_owned(), program.clone()));
        Some(path)
    }

    /// Whether the session is `owner`'s.
    pub fn check(&self, path: &str, owner: &str) -> Result<(), Failure> {
        let owners = self.owners.lock().unwrap_or_else(|p| p.into_inner());
        match owners.get(path) {
            Some((held, _)) if held == owner => Ok(()),
            _ => Err(Failure::NoSession("there is no such session".into())),
        }
    }

    /// Ends a session; true if it was there and was `owner`'s.
    pub fn close(&self, path: &str, owner: &str) -> bool {
        let mut owners = self.owners.lock().unwrap_or_else(|p| p.into_inner());
        if owners.get(path).is_some_and(|(held, _)| held == owner) {
            owners.remove(path);
            return true;
        }
        false
    }

    /// Ends every session of a connection that left the bus; their paths.
    pub fn drop_owner(&self, owner: &str) -> Vec<String> {
        let mut owners = self.owners.lock().unwrap_or_else(|p| p.into_inner());
        let gone: Vec<String> = owners
            .iter()
            .filter(|(_, (held, _))| held == owner)
            .map(|(path, _)| path.clone())
            .collect();
        for path in &gone {
            owners.remove(path);
        }
        gone
    }

    pub fn count(&self) -> usize {
        self.owners.lock().unwrap_or_else(|p| p.into_inner()).len()
    }
}

/// The object of one session, `org.freedesktop.Secret.Session`.
pub struct Session {
    pub ctx: Arc<Context>,
    pub path: String,
}

#[interface(name = "org.freedesktop.Secret.Session")]
impl Session {
    /// Ends the session. Only the connection that opened it may.
    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<(), Failure> {
        let sender = header.sender().map_or("", |sender| sender.as_str());
        self.ctx.sessions.check(&self.path, sender)?;
        self.ctx.sessions.close(&self.path, sender);
        let _ = server.remove::<Session, _>(self.path.as_str()).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(n: usize) -> Program {
        Program {
            exe: format!("/usr/bin/app{n}"),
            hash: format!("{n:064x}"),
        }
    }

    #[test]
    fn a_session_is_its_connections_and_nobody_elses() {
        let sessions = Sessions::default();
        let path = sessions.open(":1.1", &program(1)).unwrap();
        assert!(sessions.check(&path, ":1.1").is_ok());
        assert!(sessions.check(&path, ":1.2").is_err());
        assert!(
            sessions
                .check("/org/freedesktop/secrets/session/s99", ":1.1")
                .is_err()
        );
        assert!(!sessions.close(&path, ":1.2"));
        assert!(sessions.close(&path, ":1.1"));
        assert!(sessions.check(&path, ":1.1").is_err());
        assert!(!sessions.close(&path, ":1.1"));
    }

    #[test]
    fn paths_are_never_reused() {
        let sessions = Sessions::default();
        let first = sessions.open(":1.1", &program(1)).unwrap();
        assert!(sessions.close(&first, ":1.1"));
        assert_ne!(sessions.open(":1.1", &program(1)).unwrap(), first);
    }

    #[test]
    fn a_connection_and_the_service_hold_only_so_many() {
        let sessions = Sessions::default();
        for _ in 0..MOST_PER_CONNECTION {
            assert!(sessions.open(":1.1", &program(1)).is_some());
        }
        assert!(sessions.open(":1.1", &program(1)).is_none());
        assert!(sessions.open(":1.2", &program(1)).is_some());
        let sessions = Sessions::default();
        for n in 0..MOST {
            assert!(
                sessions
                    .open(&format!(":2.{}", n / 4), &program(n / 16))
                    .is_some()
            );
        }
        assert_eq!(sessions.count(), MOST);
        assert!(sessions.open(":9.9", &program(99)).is_none());
    }

    #[test]
    fn a_program_holds_only_its_share_through_all_its_connections() {
        let sessions = Sessions::default();
        for n in 0..MOST_PER_PROGRAM {
            let connection = format!(":3.{}", n / MOST_PER_CONNECTION);
            assert!(sessions.open(&connection, &program(7)).is_some());
        }
        // A new connection of the same program is refused, another program is not.
        assert!(sessions.open(":3.99", &program(7)).is_none());
        assert!(sessions.open(":4.1", &program(8)).is_some());
        assert_eq!(sessions.count(), MOST_PER_PROGRAM + 1);
    }

    #[test]
    fn a_connection_that_leaves_takes_its_sessions_with_it() {
        let sessions = Sessions::default();
        let mine = sessions.open(":1.1", &program(1)).unwrap();
        let other = sessions.open(":1.2", &program(2)).unwrap();
        assert_eq!(sessions.drop_owner(":1.1"), [mine]);
        assert_eq!(sessions.count(), 1);
        assert!(sessions.check(&other, ":1.2").is_ok());
        assert!(sessions.drop_owner(":1.1").is_empty());
    }
}
