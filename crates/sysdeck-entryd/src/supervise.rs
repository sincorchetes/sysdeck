//! What is done with one connection.

use std::{
    io::{self, Write},
    os::unix::net::UnixStream,
    process::ExitStatus,
    time::{Duration, Instant},
};

use crate::{Limit, peer_uid};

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

/// Serves a connection of the user `greeter`, and brings the greeter back when it is done. Any
/// other user is hung up on. Nothing here stops the supervisor: failures are written down.
pub fn handle(
    host: &mut impl Host,
    limit: &mut Limit,
    greeter: u32,
    connection: UnixStream,
    journal: &mut impl Write,
) {
    let mut note = |line: String| {
        // A journal that cannot be written to must not stop the login.
        let _ = writeln!(journal, "{line}");
    };
    match peer_uid(&connection) {
        Ok(uid) if uid == greeter => {}
        Ok(uid) => return note(format!("refused a connection of the user {uid}")),
        Err(error) => return note(format!("refused a connection of nobody known: {error}")),
    }
    let wait = limit.admit(Instant::now());
    if !wait.is_zero() {
        note(format!(
            "too many conversations: waiting {} s",
            wait.as_secs()
        ));
        host.pause(wait);
    }
    match host.serve(connection) {
        Ok(status) if status.success() => {}
        Ok(status) => note(format!("the worker ended with {status}")),
        Err(error) => note(format!("the worker could not be run: {error}")),
    }
    if let Err(error) = host.start_greeter() {
        note(format!("the greeter could not be started: {error}"));
    }
}

#[cfg(test)]
mod tests;
