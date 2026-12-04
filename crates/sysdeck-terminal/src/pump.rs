//! Moves the output of the program to the panel without ever blocking the UI.
//!
//! A thread does the blocking `read`. It hands chunks to an async job through a small
//! bounded queue, so a program that prints faster than the screen can follow is slowed
//! down (its `write` blocks) instead of filling memory. The job joins whatever is queued
//! into one message, up to [`BATCH_MAX`], so a flood costs one redraw per batch rather
//! than one per read, and a trickle is passed on at once.

use std::{io::Read, thread, time::Duration};

use sysdeck_panel::Job;
use tokio::sync::mpsc;

use crate::{ID, layout::PaneId};

/// Bytes per `read`.
const CHUNK: usize = 32 * 1024;
/// Chunks that may wait for the job; with [`CHUNK`] this caps the memory in flight.
const QUEUE: usize = 8;
/// Most bytes joined into one message to the panel.
const BATCH_MAX: usize = 256 * 1024;
/// How often, and how many times, a pane is asked whether its program is ready to be typed to.
const TICK: Duration = Duration::from_millis(250);
const TICKS: u32 = 60;

/// What a session tells the panel. The generation says which start of the program it
/// comes from, so the end of an old one cannot be taken for the end of the new one.
#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    pub pane: PaneId,
    pub generation: u64,
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Output(Vec<u8>),
    Ended,
    /// Time passed since something was left to be typed; `last` is the final one.
    Tick {
        last: bool,
    },
}

/// The job that reads `output` until the program closes it.
pub fn job(output: Box<dyn Read + Send>, pane: PaneId, generation: u64) -> Job {
    Job::new(ID, move |outbox| async move {
        let (tx, mut rx) = mpsc::channel(QUEUE);
        let reader = thread::Builder::new()
            .name("sysdeck-terminal-reader".into())
            .spawn(move || read_chunks(output, &tx));
        while reader.is_ok()
            && let Some(batch) = next_batch(&mut rx).await
        {
            if !outbox
                .send(Event {
                    pane,
                    generation,
                    kind: Kind::Output(batch),
                })
                .await
            {
                return;
            }
        }
        outbox
            .send(Event {
                pane,
                generation,
                kind: Kind::Ended,
            })
            .await;
    })
}

/// Fifteen seconds of ticks for a pane that has something waiting to be typed.
pub fn ticks(pane: PaneId, generation: u64) -> Job {
    Job::new(ID, move |outbox| async move {
        for tick in 1..=TICKS {
            tokio::time::sleep(TICK).await;
            let kind = Kind::Tick {
                last: tick == TICKS,
            };
            let event = Event {
                pane,
                generation,
                kind,
            };
            if !outbox.send(event).await {
                return;
            }
        }
    })
}

/// Reads until end of file or an error; on a terminal, the program closing it is one.
fn read_chunks(mut output: impl Read, tx: &mpsc::Sender<Vec<u8>>) {
    let mut buffer = vec![0; CHUNK];
    loop {
        match output.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if tx.blocking_send(buffer[..n].to_vec()).is_err() {
                    return;
                }
            }
        }
    }
}

/// Waits for output, then takes whatever else is already queued, up to the limit.
async fn next_batch(rx: &mut mpsc::Receiver<Vec<u8>>) -> Option<Vec<u8>> {
    let mut batch = rx.recv().await?;
    while batch.len() < BATCH_MAX
        && let Ok(more) = rx.try_recv()
    {
        batch.extend(more);
    }
    Some(batch)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn the_reader_sends_everything_and_stops_at_the_end() {
        let (tx, mut rx) = mpsc::channel(QUEUE);
        let data = vec![7_u8; CHUNK + 5];
        read_chunks(Cursor::new(data.clone()), &tx);
        drop(tx);
        let mut got = Vec::new();
        while let Ok(chunk) = rx.try_recv() {
            assert!(chunk.len() <= CHUNK);
            got.extend(chunk);
        }
        assert_eq!(got, data);
    }

    #[test]
    fn a_read_is_at_most_32_kib() {
        let (tx, mut rx) = mpsc::channel(QUEUE);
        read_chunks(Cursor::new(vec![7_u8; 40_000]), &tx);
        assert_eq!(rx.try_recv().unwrap().len(), 32 * 1024);
    }

    #[tokio::test]
    async fn a_batch_holds_at_most_256_kib() {
        let (tx, mut rx) = mpsc::channel(16);
        for _ in 0..9 {
            tx.send(vec![1_u8; 32 * 1024]).await.unwrap();
        }
        assert_eq!(next_batch(&mut rx).await.unwrap().len(), 256 * 1024);
        assert_eq!(next_batch(&mut rx).await.unwrap().len(), 32 * 1024);
    }

    #[test]
    fn the_reader_stops_when_the_job_is_gone() {
        let (tx, rx) = mpsc::channel(QUEUE);
        drop(rx);
        read_chunks(Cursor::new(vec![1_u8; 10]), &tx);
    }

    #[tokio::test]
    async fn queued_chunks_become_one_batch_up_to_the_limit() {
        let (tx, mut rx) = mpsc::channel(QUEUE);
        for _ in 0..3 {
            tx.send(vec![1_u8; 10]).await.unwrap();
        }
        assert_eq!(next_batch(&mut rx).await.unwrap().len(), 30);

        let (tx, mut rx) = mpsc::channel(QUEUE);
        for _ in 0..3 {
            tx.send(vec![1_u8; BATCH_MAX / 2]).await.unwrap();
        }
        assert_eq!(next_batch(&mut rx).await.unwrap().len(), BATCH_MAX);
        assert_eq!(next_batch(&mut rx).await.unwrap().len(), BATCH_MAX / 2);
    }

    #[tokio::test]
    async fn an_empty_closed_queue_has_no_batch() {
        let (tx, mut rx) = mpsc::channel::<Vec<u8>>(QUEUE);
        drop(tx);
        assert!(next_batch(&mut rx).await.is_none());
    }

    #[tokio::test]
    async fn the_job_reports_the_output_and_then_the_end() {
        let (tx, mut rx) = mpsc::channel(16);
        job(Box::new(Cursor::new(b"hello".to_vec())), 5, 3)
            .into_future(tx)
            .await;
        let mut kinds = Vec::new();
        while let Ok(update) = rx.try_recv() {
            assert_eq!(update.panel, ID);
            let event = update.message.downcast::<Event>().unwrap();
            assert_eq!((event.pane, event.generation), (5, 3));
            kinds.push(event.kind);
        }
        assert_eq!(kinds, [Kind::Output(b"hello".to_vec()), Kind::Ended]);
    }
}
