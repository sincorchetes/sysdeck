//! Reading what the class says while a restore goes: lines of progress, and then the reply. Told as they
//! arrive and not kept; a person's cancel closes the way in which the class is spoken to, which the
//! class takes for the other end giving up, and waits (a little) for it to be gone.

use sysdeck_backup_wire::{
    RestoreCounts, RestoreFailure, RestoreRequest, decode_progress, decode_reply,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    time::{Instant, timeout_at},
};

use super::{Answer, Call, Cancel, Cause, LocalRestores, MOST_LINES, REPLY_LINE, Told};

/// The moment `wait` from now. One that the clock cannot count is now: the wait is over.
fn after(wait: std::time::Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(wait).unwrap_or(now)
}

enum Step {
    Cancel,
    Read(Result<std::io::Result<usize>, tokio::time::error::Elapsed>),
}

impl Call {
    /// The reply of the class to a restore. If `cancel` is notified the class is told by closing the
    /// way in, and what it says until it is gone is still read: a restore that was whole by then is
    /// heard as whole, and one that was cut is `Closed`.
    pub(super) async fn read_restore(
        &self,
        request: &RestoreRequest,
        told: Told,
        cancel: Cancel,
    ) -> Answer<RestoreCounts> {
        let stream = self.connect(&request.encode()).await?;
        let (read, mut write) = stream.into_split();
        let mut reader = BufReader::new(read);
        let mut deadline = after(self.restore_wait);
        let mut cancelled = false;
        let mut line = Vec::new();
        for _ in 0..MOST_LINES {
            line.clear();
            let read = loop {
                let mut limited = (&mut reader).take(REPLY_LINE);
                let step = tokio::select! {
                    () = cancel.notified(), if !cancelled => Step::Cancel,
                    read = timeout_at(deadline, limited.read_until(b'\n', &mut line)) => {
                        Step::Read(read)
                    }
                };
                match step {
                    Step::Cancel => {
                        cancelled = true;
                        let _ = write.shutdown().await;
                        deadline = deadline.min(after(self.cancel_wait));
                    }
                    Step::Read(read) => break read,
                }
            };
            let read = match read {
                Ok(read) => read,
                // Told to stop and not gone in time: not a cancel that was confirmed.
                Err(_) if cancelled => {
                    self.lost(Cause::TooSlow);
                    return Ok(Err(RestoreFailure::Failed));
                }
                Err(_) => return Err(self.lost(Cause::TooSlow)),
            };
            read.map_err(|_| self.lost(Cause::Broken))?;
            if line.len() as u64 >= REPLY_LINE && line.last() != Some(&b'\n') {
                return Err(self.lost(Cause::TooLong));
            }
            let text = std::str::from_utf8(&line).map_err(|_| self.lost(Cause::NotProtocol))?;
            let text = text
                .strip_suffix('\n')
                .ok_or_else(|| self.lost(Cause::Closed))?;
            match decode_progress(text) {
                Some(Ok(so_far)) => told(so_far),
                Some(Err(_)) => return Err(self.lost(Cause::NotProtocol)),
                None => return decode_reply(text).map_err(|_| self.lost(Cause::NotProtocol)),
            }
        }
        Err(self.lost(Cause::TooLong))
    }
}

impl LocalRestores {
    /// How long a restore that was told to stop is waited for (the tests do not wait for ten seconds).
    #[must_use]
    pub fn with_cancel_wait(mut self, wait: std::time::Duration) -> Self {
        self.call.cancel_wait = wait;
        self
    }
}
