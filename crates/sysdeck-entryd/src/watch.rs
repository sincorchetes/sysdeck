//! While nobody is connected: that the greeter is there, and a console when it will not stay.
//! A mistake of ours must not leave a machine with a blank screen and no way in.
//!
//! This does not rely on how the greeter ends, which its window and compositor may not tell, and
//! nothing but the supervisor starts it again, so it never comes back over a session.

use std::io::Write;

use crate::Host;

/// How many times the greeter may be found gone, with nothing connected, before the console.
const MOST: u32 = 3;

#[derive(Default)]
pub struct Watch {
    gone: u32,
}

impl Watch {
    /// A connection arrived, so the greeter works.
    pub fn connected(&mut self) {
        self.gone = 0;
    }

    /// Nothing arrived for a while.
    pub fn idle(&mut self, host: &mut impl Host, journal: &mut impl Write) {
        // Past `MOST` the console was given: it is left alone.
        if self.gone > MOST || host.greeter_running() {
            return;
        }
        self.gone += 1;
        let (what, result) = if self.gone > MOST {
            ("giving the console back", host.console())
        } else {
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
