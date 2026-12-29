//! The program in the window, and the thread that reads what it writes.
//!
//! What it writes is read by a thread that blocks, and goes to the loop through a channel with a
//! bound: a program that floods its output waits for the window to take it, and the memory does not
//! grow. The channel closing is how the window learns that the program ended.

use std::io::{self, Read};
use std::thread;

use sysdeck_terminal::host::{Session, Size, Spawner};
use sysdeck_wayland::reexports::calloop::channel::{Channel, SyncSender, sync_channel};

/// Chunks of output that wait to be drawn.
const QUEUE: usize = 32;
const CHUNK: usize = 8 * 1024;

/// What comes from the program.
#[derive(Debug, PartialEq, Eq)]
pub enum Output {
    /// Something it wrote.
    Chunk(Vec<u8>),
    /// It ended. Said by a message of its own: a channel with a bound does not wake the loop when its
    /// sender is dropped (`calloop` pings only for a channel with none), and a window whose program
    /// ended would wait for ever.
    Ended,
}

pub struct Program {
    pub session: Box<dyn Session>,
    pub output: Channel<Output>,
}

/// Says that the program ended when the thread that reads it does, by whatever way it leaves:
/// the end, an error, the window gone, or a panic. If the window is gone there is nobody to tell.
struct Ending(SyncSender<Output>);

impl Drop for Ending {
    fn drop(&mut self) {
        let _ = self.0.send(Output::Ended);
    }
}

fn pump(mut from: Box<dyn Read + Send>, to: SyncSender<Output>) {
    let to = Ending(to);
    let mut chunk = [0; CHUNK];
    loop {
        match from.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(read) => {
                if to.0.send(Output::Chunk(chunk[..read].to_vec())).is_err() {
                    return;
                }
            }
        }
    }
}

/// Starts the program of `spawner` with a screen of `size` cells.
pub fn start(spawner: &dyn Spawner, size: Size) -> io::Result<Program> {
    let spawned = spawner.spawn(size, None)?;
    let (sender, output) = sync_channel(QUEUE);
    let from = spawned.output;
    thread::spawn(move || pump(from, sender));
    Ok(Program {
        session: spawned.session,
        output,
    })
}

#[cfg(test)]
mod tests;
