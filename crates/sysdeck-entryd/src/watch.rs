//! That the greeter is there, and a console when it will not stay.
//! A mistake of ours must not leave a machine with a blank screen and no way in.
//!
//! This does not rely on how the greeter ends, which its window and compositor may not tell, and
//! nothing but the supervisor starts it again, so it never comes back over a session. What it
//! does rely on is how the worker ended: a login that worked is the one start that is not a
//! crash, since the worker stopped the greeter for that session.

use std::{
    collections::VecDeque,
    io::Write,
    time::{Duration, Instant},
};

use crate::{Ended, Host};

/// How many times the greeter is started again in [`WITHIN`] before the console. Counted by time
/// and not by connections: a greeter connects as soon as it is up, also one that then crashes.
const MOST: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Watch {
    /// When the greeter was last started again.
    restarts: VecDeque<Instant>,
    gave_up: bool,
    /// A session ran: the worker stopped the greeter before it, so the greeter is not there
    /// because it was meant not to be, and the next start is owed to the screen, not a crash.
    after_session: bool,
}

impl Watch {
    /// Is told how a connection ended (`handle`). Only a conversation that ended with somebody
    /// logged in, whose session is over by now, makes the next start of the greeter not counted
    /// (finding A-05 of the audit of 2026-12-29: four short sessions in a minute gave the console
    /// back for good); one with nobody logged in, a worker that failed or a connection hung up on
    /// never does. A login whose session then failed to start or to close counts as one: the
    /// worker had stopped the greeter all the same, so its next start is no crash either.
    pub fn ended(&mut self, how: Option<Ended>) {
        if matches!(how, Some(Ended::LoggedIn | Ended::LoggedInThenFailed)) {
            self.after_session = true;
        }
    }

    /// Starts the greeter again if it is gone. Once the console is given, it is left alone.
    pub fn look(&mut self, host: &mut impl Host, now: Instant, journal: &mut impl Write) {
        // Owed once, at the first look after the session, whatever that look finds.
        let owed = std::mem::take(&mut self.after_session);
        if self.gave_up || host.greeter_running() {
            return;
        }
        if owed {
            let result = host.start_greeter();
            let _ = writeln!(journal, "a session ended: starting the greeter");
            if let Err(error) = result {
                let _ = writeln!(journal, "starting the greeter failed: {error}");
            }
            return;
        }
        while self
            .restarts
            .front()
            .is_some_and(|&then| then.checked_add(WITHIN).is_some_and(|end| now >= end))
        {
            self.restarts.pop_front();
        }
        let (what, result) = if self.restarts.len() >= MOST {
            self.gave_up = true;
            ("giving the console back", host.console())
        } else {
            self.restarts.push_back(now);
            ("starting the greeter again", host.start_greeter())
        };
        // A journal that cannot be written to must not stop the fallback.
        let _ = writeln!(journal, "the greeter is not running: {what}");
        if let Err(error) = result {
            let _ = writeln!(journal, "{what} failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests;
