//! The side channel to the portal (`sysdeck-pixels`): on a card whose buffers cannot be read by
//! the program that asked for them (NVIDIA draws into tiled ones), the compositor reads the
//! picture back itself after drawing it and sends the pixels. The channel is the output of the
//! portal and no other program has it, so it gives nothing that the protocol does not: only the
//! pixels of buffers the portal handed over for a capture the user chose.

use std::collections::HashSet;
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::renderer::ExportMem;
use sysdeck_compositor::backend::renderer::gles::{GlesRenderer, GlesTarget};
use sysdeck_compositor::reexports::wayland_server::Resource;
use sysdeck_compositor::reexports::wayland_server::backend::ClientId;
use sysdeck_compositor::utils::{Buffer, Rectangle, Size};
use sysdeck_compositor::wayland::image_copy_capture::{CaptureFailureReason, Frame};
use sysdeck_pixels::{Command, Header, read_command, write_picture};

use crate::state::State;

/// Pictures waiting to be written: a program asks for one at a time, so this is only a bound
/// for one that does not.
const MOST_WAITING: usize = 8;

/// The most buffers one program may ask the pixels of.
const MOST_WANTED: usize = 64;

pub struct PixelOut {
    client: ClientId,
    send: SyncSender<(Header, Vec<u8>)>,
    wanted: Arc<Mutex<HashSet<u32>>>,
    /// False once the program closed the channel or it cannot be written.
    open: Arc<AtomicBool>,
}

fn locked(wanted: &Mutex<HashSet<u32>>) -> MutexGuard<'_, HashSet<u32>> {
    wanted
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl PixelOut {
    /// Serves the channel to the program of `client`, with threads of its own so that a program
    /// that reads slowly never stops the compositor.
    pub fn start(stream: UnixStream, client: ClientId) -> io::Result<Self> {
        let mut reader = stream.try_clone()?;
        let wanted = Arc::new(Mutex::new(HashSet::new()));
        let (send, waiting) = sync_channel::<(Header, Vec<u8>)>(MOST_WAITING);
        let open = Arc::new(AtomicBool::new(true));
        let (asked, still) = (Arc::clone(&wanted), Arc::clone(&open));
        thread::spawn(move || {
            // A command that is not one, or a channel that closes, ends what is wanted.
            while let Ok(Some(command)) = read_command(&mut reader) {
                apply(&mut locked(&asked), command);
            }
            locked(&asked).clear();
            still.store(false, Ordering::Relaxed);
        });
        let mut writer = stream;
        let still = Arc::clone(&open);
        thread::spawn(move || {
            for (header, pixels) in waiting {
                if write_picture(&mut writer, &header, &pixels).is_err() {
                    break;
                }
            }
            still.store(false, Ordering::Relaxed);
        });
        Ok(Self {
            client,
            send,
            wanted,
            open,
        })
    }

    /// Whether the program still has the channel.
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    /// Whether the pixels of this buffer of this program were asked for.
    pub fn wants(&self, client: &ClientId, buffer: u32) -> bool {
        self.client == *client && locked(&self.wanted).contains(&buffer)
    }

    /// Queues a picture; an error says why it could not be, and then the frame is not given.
    pub fn give(&self, header: Header, pixels: Vec<u8>) -> Result<(), &'static str> {
        self.send
            .try_send((header, pixels))
            .map_err(|error| match error {
                TrySendError::Full(_) => "the portal does not take the pixels fast enough",
                TrySendError::Disconnected(_) => "the channel of pixels is closed",
            })
    }
}

fn apply(wanted: &mut HashSet<u32>, command: Command) {
    match command {
        Command::Want(buffer) if wanted.len() < MOST_WANTED => {
            wanted.insert(buffer);
        }
        Command::Want(_) => {}
        Command::Drop(buffer) => {
            wanted.remove(&buffer);
        }
    }
}

/// After a picture was drawn into the buffer of a frame: if the program asked for the pixels of
/// that buffer, they are read back and sent, and the frame is not given unless they were.
pub fn give_if_wanted(
    renderer: &mut GlesRenderer,
    target: &GlesTarget<'_>,
    state: &State,
    frame: &Frame,
    (width, height): (i32, i32),
    format: Fourcc,
) -> Result<(), CaptureFailureReason> {
    let buffer = frame.buffer();
    let Some(client) = buffer.client().map(|client| client.id()) else {
        return Ok(());
    };
    let id = buffer.id().protocol_id();
    let Some(out) = state
        .capture
        .pixels
        .iter()
        .find(|out| out.wants(&client, id))
    else {
        return Ok(());
    };
    let failed = |why: &str| {
        eprintln!("sysdeck-wm: the pixels of a picture were not given: {why}");
        CaptureFailureReason::Unknown
    };
    let size = (
        u32::try_from(width).map_err(|e| failed(&e.to_string()))?,
        u32::try_from(height).map_err(|e| failed(&e.to_string()))?,
    );
    let pixels = read_back(renderer, target, size, format).map_err(|why| failed(&why))?;
    let header = Header::new(id, size, format as u32).ok_or_else(|| failed("a size"))?;
    out.give(header, pixels).map_err(failed)
}

/// What the card holds in the target, as the portal reads it: rows tight, each pixel in the
/// format of the buffer. The rows are kept as they come: the target is a `dmabuf`, which the
/// renderer fills the way up that memory is read, and the mapping says `flipped` always (it is
/// true of a window, not of this), so turning them over would show the picture upside down.
pub fn read_back(
    renderer: &mut GlesRenderer,
    target: &GlesTarget<'_>,
    (width, height): (u32, u32),
    format: Fourcc,
) -> Result<Vec<u8>, String> {
    let size = Size::<i32, Buffer>::from((
        i32::try_from(width).map_err(|e| e.to_string())?,
        i32::try_from(height).map_err(|e| e.to_string())?,
    ));
    let mapping = renderer
        .copy_framebuffer(target, Rectangle::from_size(size), Fourcc::Abgr8888)
        .map_err(|error| error.to_string())?;
    let bytes = renderer
        .map_texture(&mapping)
        .map_err(|error| error.to_string())?;
    arrange(bytes, (width, height), format)
}

/// The pixels read as `RGBA` bytes, put as the buffer keeps them. Pure, for the tests.
fn arrange(rgba: &[u8], (width, height): (u32, u32), format: Fourcc) -> Result<Vec<u8>, String> {
    let row = (width as usize).saturating_mul(4);
    if row == 0 || rgba.len() != row.saturating_mul(height as usize) {
        return Err("the card gave a picture that is not the size of the buffer".into());
    }
    let mut out = rgba.to_vec();
    // `Argb8888` and `Xrgb8888` are blue first in memory: red and blue change places.
    if matches!(format, Fourcc::Argb8888 | Fourcc::Xrgb8888) {
        for pixel in out.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
