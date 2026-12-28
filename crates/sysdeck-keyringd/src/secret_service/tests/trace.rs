//! A LABORATORY, NOT TO BE MERGED: every event that zbus traces is written to the output of the
//! test, with the time since the first one, so that a test that does not end says which message
//! was the last.

use std::{
    fmt::{Debug, Write},
    sync::OnceLock,
    time::Instant,
};

use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};

/// As much of one event as is printed.
const MOST: usize = 600;

struct Print(Instant);

struct Line(String);

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

impl Subscriber for Print {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = Line(String::new());
        event.record(&mut line);
        let text: String = line.0.chars().take(MOST).collect();
        eprintln!(
            "[{:>9.3?} {:?}] {}{text}",
            self.0.elapsed(),
            std::thread::current().id(),
            event.metadata().target()
        );
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// Starts the printing, once for the process.
pub(super) fn begin() {
    static BEGUN: OnceLock<()> = OnceLock::new();
    BEGUN.get_or_init(|| {
        let _ = tracing::subscriber::set_global_default(Print(Instant::now()));
    });
}

/// A step of the test itself, in the same output.
pub(super) fn step(what: &str) {
    eprintln!("[step {:?}] {what}", std::thread::current().id());
}
