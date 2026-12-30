//! What is done with one connection.

use std::{
    io::{self, Write},
    os::unix::net::UnixStream,
    process::ExitStatus,
    time::{Duration, Instant},
};

use crate::{Ended, Limit, peer_uid};

/// What a worker ends with when its conversation ended with nobody logged in. It is not a
/// failure of the worker, and is not written down as one: the worker said it itself. The worker
/// has the same number (`sysdeck-entry-worker`, whose tests compare the two).
pub const NOBODY_LOGGED_IN: i32 = 3;
/// What a worker ends with when somebody logged in and their session failed after the greeter
/// was told to leave: it could not be started, or PAM could not close it. The worker has the
/// same number.
pub const LOGGED_IN_THEN_FAILED: i32 = 4;

/// What the supervisor does to the machine.
pub trait Host {
    /// Starts the greeter; one that is already running is left as it is.
    fn start_greeter(&mut self) -> io::Result<()>;
    fn greeter_running(&mut self) -> bool;
    /// Puts the text console back where the greeter was, which stops the greeter.
    fn console(&mut self) -> io::Result<()>;
    /// Runs a worker for this connection and returns when it ends, which for a login that worked
    /// is when the session ends.
    fn serve(&mut self, connection: UnixStream) -> io::Result<ExitStatus>;
    fn pause(&mut self, wait: Duration);
}

/// Serves a connection of the user `greeter`. Any other user is hung up on, and does not count
/// for the limit. Nothing here stops the supervisor: failures are written down. Says how the
/// conversation ended, `None` for a connection that was hung up on: the watch needs to know that
/// a session ran, since the worker stops the greeter before it.
pub fn handle(
    host: &mut impl Host,
    limit: &mut Limit,
    greeter: u32,
    connection: UnixStream,
    journal: &mut impl Write,
) -> Option<Ended> {
    let mut note = |line: String| {
        // A journal that cannot be written to must not stop the login.
        let _ = writeln!(journal, "{line}");
    };
    match peer_uid(&connection) {
        Ok(uid) if uid == greeter => {}
        Ok(uid) => {
            note(format!("refused a connection of the user {uid}"));
            return None;
        }
        Err(error) => {
            note(format!("refused a connection of nobody known: {error}"));
            return None;
        }
    }
    let wait = limit.admit(Instant::now());
    if !wait.is_zero() {
        note(format!(
            "too many conversations, or too many that ended with nobody logged in: waiting {} s",
            // Rounded up: a wait of less than a second is not "0 s".
            wait.as_millis().div_ceil(1000)
        ));
        host.pause(wait);
    }
    // Whatever is not a login that worked makes the next ones wait: a worker that fails must not
    // be a way to try again for nothing.
    let how = match host.serve(connection) {
        Ok(status) if status.success() => Ended::LoggedIn,
        Ok(status) if status.code() == Some(NOBODY_LOGGED_IN) => Ended::Nobody,
        Ok(status) if status.code() == Some(LOGGED_IN_THEN_FAILED) => {
            note("a session failed after its login: the worker said why".to_owned());
            Ended::LoggedInThenFailed
        }
        Ok(status) => {
            note(format!("the worker ended with {status}"));
            Ended::Nobody
        }
        Err(error) => {
            note(format!("the worker could not be run: {error}"));
            Ended::Nobody
        }
    };
    limit.ended(Instant::now(), how);
    Some(how)
}

#[cfg(test)]
mod tests;
