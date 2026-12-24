//! What a panic says. The compositor is the session: when it dies the session ends and the user
//! is back at the login screen, which is the safe end (a screen that was locked is not unlocked
//! by a crash, as it would be by a restart). So the one thing to do for a crash is to leave in
//! the journal what the user would need to understand it: where, in which thread, how long it had
//! been up and the path of the code, whether or not `RUST_BACKTRACE` was set.

use std::any::Any;
use std::backtrace::Backtrace;
use std::io::Write;
use std::panic::{self, PanicHookInfo};
use std::process;
use std::thread;
use std::time::{Duration, Instant};

/// The text of what a panic carried, which is a `&str` or a `String` unless someone sent
/// something odder.
fn message_of(payload: &dyn Any) -> &str {
    if let Some(text) = payload.downcast_ref::<&str>() {
        text
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text
    } else {
        "(no message)"
    }
}

/// What is written for a panic.
fn report(
    thread: &str,
    place: &str,
    message: &str,
    up: Duration,
    backtrace: &impl std::fmt::Display,
) -> String {
    format!(
        "sysdeck-wm: PANIC in thread '{thread}' at {place} after {} s: {message}\n\
         sysdeck-wm: version {}; the session ends and the login screen comes back\n\
         sysdeck-wm: path of the code:\n{backtrace}",
        up.as_secs(),
        crate::build_info::VERSION.summary(),
    )
}

/// Writes the report where the journal takes it, and ends the process if the panic was not on
/// the main thread: a compositor with a thread less is not one to leave running.
fn on_panic(started: Instant, info: &PanicHookInfo<'_>) {
    let current = thread::current();
    let name = current.name().unwrap_or("(unnamed)");
    let place = info
        .location()
        .map_or_else(|| "an unknown place".to_owned(), ToString::to_string);
    let text = report(
        name,
        &place,
        message_of(info.payload()),
        started.elapsed(),
        &Backtrace::force_capture(),
    );
    // A closed standard error must not turn this into a second panic.
    let _ = writeln!(std::io::stderr(), "{text}");
    if name != "main" {
        process::abort();
    }
}

/// From now on a panic is reported as above.
pub fn install() {
    let started = Instant::now();
    panic::set_hook(Box::new(move |info| on_panic(started, info)));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
