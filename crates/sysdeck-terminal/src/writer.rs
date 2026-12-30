//! What is written to a program goes through a thread of its own, with a bounded queue, so the
//! loop of the TUI never waits on it.

use std::{
    io::{self, Write},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
};

/// Writes waiting for a program that is not reading; past this they are refused.
const PENDING_WRITES: usize = 256;

/// The end of the queue that the panel writes to.
pub struct Writer(SyncSender<Vec<u8>>);

impl Writer {
    /// Writes on a thread of its own. A long paste fills the terminal's buffer while the program
    /// echoes it, so writing from the thread that reads that echo would stop both for good; and
    /// the console of a machine whose guest stops reading would hold the whole TUI for as long
    /// as each write waits (finding A-55 of the audit of 2026-12-29).
    pub fn spawn(mut writer: Box<dyn Write + Send>) -> Self {
        let (sender, receiver) = sync_channel::<Vec<u8>>(PENDING_WRITES);
        thread::spawn(move || {
            for bytes in receiver {
                if writer
                    .write_all(&bytes)
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        Self(sender)
    }

    /// Queues `bytes`, or refuses them at once when the program is not reading or is gone.
    pub fn write_all(&self, bytes: &[u8]) -> io::Result<()> {
        self.0
            .try_send(bytes.to_vec())
            .map_err(|error| io::Error::other(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    /// A program that never reads: every write waits for ever.
    struct Stuck(mpsc::Receiver<()>);

    impl Write for Stuck {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            let _ = self.0.recv();
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_program_that_does_not_read_never_holds_the_writer_and_is_refused_past_the_queue() {
        let (release, held) = mpsc::channel();
        let writer = Writer::spawn(Box::new(Stuck(held)));
        let start = Instant::now();
        let taken = (0..PENDING_WRITES * 2)
            .take_while(|_| writer.write_all(b"\x1b[6n").is_ok())
            .count();
        // The queue, and the one the thread may already hold.
        assert!(
            (PENDING_WRITES..=PENDING_WRITES + 1).contains(&taken),
            "{taken}"
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        drop(release);
    }

    #[test]
    fn what_is_written_reaches_the_program_in_order() {
        let (sender, received) = mpsc::channel();
        struct Seen(mpsc::Sender<Vec<u8>>);
        impl Write for Seen {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.send(bytes.to_vec()).unwrap();
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let writer = Writer::spawn(Box::new(Seen(sender)));
        writer.write_all(b"one").unwrap();
        writer.write_all(b"two").unwrap();
        let next = || received.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!((next(), next()), (b"one".to_vec(), b"two".to_vec()));
    }
}
