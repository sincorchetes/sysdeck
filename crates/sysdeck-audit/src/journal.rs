//! Where the service writes down what it was asked and what it did.

use std::{
    io::{self, Write},
    sync::Mutex,
    time::Instant,
};

use crate::limit::{Limiter, Verdict};

pub trait Journal {
    /// Writes one line.
    fn note(&self, line: &str);

    /// Whether one more refused request of `uid` is written (`limit.rs`). A journal that keeps
    /// no count writes every one.
    fn refusal(&self, _uid: Option<u32>, _now: Instant) -> Verdict {
        Verdict::Write { skipped: 0 }
    }
}

/// Writes the lines to a stream. With systemd, standard error goes to the journal. The refusals
/// of each user are written up to a few in a while.
pub struct WriterJournal<W> {
    out: Mutex<W>,
    refusals: Mutex<Limiter>,
}

impl<W> WriterJournal<W> {
    pub fn new(out: W) -> Self {
        Self {
            out: Mutex::new(out),
            refusals: Mutex::default(),
        }
    }
}

impl WriterJournal<io::Stderr> {
    pub fn stderr() -> Self {
        Self::new(io::stderr())
    }
}

impl<W: Write> Journal for WriterJournal<W> {
    fn note(&self, line: &str) {
        // A journal that cannot be written to must not stop the service.
        if let Ok(mut out) = self.out.lock() {
            let _ = writeln!(out, "{line}");
        }
    }

    fn refusal(&self, uid: Option<u32>, now: Instant) -> Verdict {
        // A count that cannot be taken writes the line: a refusal is never lost for it.
        self.refusals
            .lock()
            .map_or(Verdict::Write { skipped: 0 }, |mut limiter| {
                limiter.refusal(uid, now)
            })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// A stream the test can read back.
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn every_note_is_a_line_of_its_own() {
        let out = Shared::default();
        let journal = WriterJournal::new(out.clone());
        journal.note("first");
        journal.note("second");
        let written = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        assert_eq!(written, "first\nsecond\n");
    }

    #[test]
    fn the_journal_of_a_service_keeps_a_count_of_refusals_and_another_journal_writes_all() {
        let journal = WriterJournal::new(Shared::default());
        let now = Instant::now();
        for _ in 0..crate::limit::BURST {
            assert_eq!(journal.refusal(Some(7), now), Verdict::Write { skipped: 0 });
        }
        assert_eq!(journal.refusal(Some(7), now), Verdict::Skip);
        struct Plain;
        impl Journal for Plain {
            fn note(&self, _: &str) {}
        }
        for _ in 0..=crate::limit::BURST {
            assert_eq!(Plain.refusal(Some(7), now), Verdict::Write { skipped: 0 });
        }
    }

    #[test]
    fn a_stream_that_fails_does_not_stop_the_service() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("closed"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        WriterJournal::new(Broken).note("nobody hears this");
    }
}
