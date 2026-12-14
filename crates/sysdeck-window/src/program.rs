//! The program in the window: sysdeck itself, in a pseudo-terminal. The window runs nothing
//! else; a shell is sysdeck's Terminal panel.

use std::{
    io::{self, Read},
    path::PathBuf,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
};

use sysdeck_terminal::host::{Session, Size, Spawner, SystemSpawner};

/// Chunks of output waiting to be drawn: a flood slows the program instead of filling memory.
const QUEUE: usize = 32;
const CHUNK: usize = 8 * 1024;

pub struct Program {
    pub session: Box<dyn Session>,
    pub output: Receiver<Vec<u8>>,
}

/// `name` beside this program, or the one the path finds.
fn beside(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .map(|path| path.with_file_name(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

fn pump(mut from: Box<dyn Read + Send>, to: SyncSender<Vec<u8>>, wake: impl Fn()) {
    let mut chunk = [0; CHUNK];
    loop {
        match from.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                if to.send(chunk[..read].to_vec()).is_err() {
                    break;
                }
                wake();
            }
        }
    }
    // The channel closing is how the window learns the program ended.
    drop(to);
    wake();
}

/// Starts `program`, which is one of ours; `wake` is called whenever there is output to take.
pub fn start(
    size: Size,
    program: &str,
    arguments: Vec<String>,
    wake: impl Fn() + Send + 'static,
) -> io::Result<Program> {
    let spawned = SystemSpawner::command(beside(program), arguments).spawn(size, None)?;
    let (sender, output) = sync_channel(QUEUE);
    let from = spawned.output;
    thread::spawn(move || pump(from, sender, wake));
    Ok(Program {
        session: spawned.session,
        output,
    })
}
