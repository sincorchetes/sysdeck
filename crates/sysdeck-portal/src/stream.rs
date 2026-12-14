//! A screen shared as a stream of PipeWire: the pictures the compositor draws into our buffer
//! of the card are copied, by the processor, into the memory PipeWire gives, which is what the
//! programs that read the stream see. The card's own buffer is not handed over: that would
//! need `unsafe` (`docs/design/screencast.md`).
//!
//! Two threads: one follows the screen and one runs the loop of PipeWire. A picture is handed
//! from the first to the second in one slot (only the newest matters), and the second is told
//! with a message, which is what makes PipeWire ask for a buffer.

mod follow;
mod video;

#[cfg(test)]
mod daemon;

#[cfg(test)]
mod reader;

#[cfg(test)]
mod tests;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use pipewire as pw;
use pw::channel::{Sender, channel};
use pw::context::ContextRc;
use pw::main_loop::MainLoopRc;
use pw::properties::properties;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;
use pw::stream::{StreamFlags, StreamRc, StreamState};
use wayland_client::Connection;

use crate::beat::{Beat, Needed};
use crate::oneshot;
use follow::follow;
use sysdeck_capture::{Picture, Probe, Spec};

/// How long the screen may take to be followed before there is nothing to share.
const START_WAIT: Duration = Duration::from_secs(5);

/// What the loop of PipeWire is told.
enum Message {
    /// A new picture is in the slot.
    Frame,
    /// The screen is another size: what the programs that read are told of the pictures changes.
    Format(Spec),
    /// Nothing more will come.
    Quit,
}

/// The newest picture not yet given to a program.
type Slot = Arc<Mutex<Option<Picture>>>;

/// A share going on. Dropping it, or [`Share::stop`], ends it.
pub struct Share {
    stop: Arc<AtomicBool>,
    /// While the screen is followed it waits for the compositor: the beat goes on until it ends.
    beat: Option<Needed>,
}

impl Share {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts sharing a screen. The node of the stream is answered once it is there; if it cannot
/// be made the answer is an error, or nothing if the thread died.
pub fn start(
    connection: Connection,
    source: Source,
    beat: &Beat,
) -> (Share, oneshot::Receiver<Result<Started, String>>) {
    // Asked for before the thread that follows the screen starts, which asks the compositor
    // things as soon as it does.
    let needed = beat.needed();
    let follower = move |feeding| follow(&connection, source, feeding);
    let (mut share, node) = start_with(Box::new(follower), None);
    share.beat = Some(needed);
    (share, node)
}

/// What is followed: a screen of the list, or a window by the identifier the compositor lists it
/// with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Screen(usize),
    Window(String),
}

/// What is shared, with the pointer in the picture or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub target: Target,
    pub pointer: bool,
}

/// What the program that asked is told when the stream is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub node: u32,
    /// The size of its pictures, in pixels.
    pub size: (i32, i32),
}

/// Where the pictures come from: something that puts them in the slot until told to stop.
type Follower = Box<dyn FnOnce(Feeding) + Send>;

/// What the one that follows the screen is given to work with.
struct Feeding {
    stop: Arc<AtomicBool>,
    tell: Sender<Message>,
    slot: Slot,
    spec: mpsc::Sender<Result<Spec, String>>,
}

/// [`start`] with the pictures from anywhere, and PipeWire at `remote` if it is not the usual.
fn start_with(
    follower: Follower,
    remote: Option<PathBuf>,
) -> (Share, oneshot::Receiver<Result<Started, String>>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (reply, node) = oneshot::channel();
    let flag = stop.clone();
    thread::spawn(move || {
        let outcome = run(follower, remote.as_deref(), &flag, reply);
        // The loop is over, whatever the reason: the screen is followed no more.
        flag.store(true, Ordering::Relaxed);
        if let Err(error) = outcome {
            eprintln!("xdg-desktop-portal-sysdeck: the stream ended: {error}");
        }
    });
    (Share { stop, beat: None }, node)
}

fn run(
    follower: Follower,
    remote: Option<&Path>,
    stop: &Arc<AtomicBool>,
    reply: oneshot::Sender<Result<Started, String>>,
) -> Result<(), Box<dyn Error>> {
    pw::init();
    let (tell, frames) = channel::<Message>();
    let slot = Slot::default();
    let (spec_tx, spec_rx) = mpsc::channel();
    let feeding = Feeding {
        stop: stop.clone(),
        tell: tell.clone(),
        slot: slot.clone(),
        spec: spec_tx,
    };
    thread::spawn(move || follower(feeding));
    let spec = match spec_rx.recv_timeout(START_WAIT) {
        Ok(Ok(spec)) => spec,
        Ok(Err(error)) => return Err(error.into()),
        Err(RecvTimeoutError::Timeout) => return Err("the screen took too long to follow".into()),
        Err(RecvTimeoutError::Disconnected) => return Err("the screen was not followed".into()),
    };
    let mainloop = MainLoopRc::new(None)?;
    let context = ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(remote.map(|path| {
        properties! { *pw::keys::REMOTE_NAME => path.to_string_lossy().as_ref() }
    }))?;
    let stream = StreamRc::new(
        core,
        "sysdeck screen",
        properties! {
            *pw::keys::NODE_NAME => "sysdeck-screen",
            *pw::keys::NODE_DESCRIPTION => "Screen shared by sysdeck",
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;
    let waiting = slot.clone();
    let data = Data {
        slot,
        reply: Some(reply),
        size: (i32::try_from(spec.width)?, i32::try_from(spec.height)?),
        quit: mainloop.clone(),
        copying: Probe::new("copy to PipeWire"),
    };
    let _listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed(|stream, data, _, state| data.state_changed(stream.node_id(), state))
        .process(|stream, data| data.process(stream))
        .register()?;
    let format = video::format_param(&spec).ok_or("the pictures have no format to offer")?;
    let buffers = video::buffers_param(&spec).ok_or("the pictures have no size to offer")?;
    let mut params = [
        Pod::from_bytes(&format).ok_or("a format that cannot be said")?,
        Pod::from_bytes(&buffers).ok_or("buffers that cannot be said")?,
    ];
    // This stream sets the pace: a picture is asked for when the screen has changed.
    stream.connect(
        Direction::Output,
        None,
        StreamFlags::DRIVER | StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    let driven = stream.clone();
    let quit = mainloop.clone();
    let _frames = frames.attach(mainloop.loop_(), move |message| match message {
        Message::Frame => {
            // Fails while nothing reads the stream: the picture waits in the slot.
            let _ = driven.trigger_process();
        }
        Message::Format(spec) => {
            // A picture of the size before is no use to those who read the new one.
            waiting
                .lock()
                .unwrap_or_else(|gone| gone.into_inner())
                .take();
            if let Err(error) = renegotiate(&driven, &spec) {
                eprintln!("xdg-desktop-portal-sysdeck: the new size was not said: {error}");
            }
        }
        Message::Quit => quit.quit(),
    });
    mainloop.run();
    Ok(())
}

/// Tells the programs that read the stream what the pictures are like now.
fn renegotiate(stream: &pw::stream::Stream, spec: &Spec) -> Result<(), Box<dyn Error>> {
    let format = video::format_param(spec).ok_or("the pictures have no format to offer")?;
    let buffers = video::buffers_param(spec).ok_or("the pictures have no size to offer")?;
    let mut params = [
        Pod::from_bytes(&format).ok_or("a format that cannot be said")?,
        Pod::from_bytes(&buffers).ok_or("buffers that cannot be said")?,
    ];
    stream.update_params(&mut params)?;
    Ok(())
}

/// What the callbacks of the stream share.
struct Data {
    slot: Slot,
    reply: Option<oneshot::Sender<Result<Started, String>>>,
    /// The size of the pictures when it started.
    size: (i32, i32),
    quit: MainLoopRc,
    /// What copying each picture to PipeWire costs (`SYSDECK_CAPTURE_TIMINGS`).
    copying: Probe,
}

impl Data {
    fn state_changed(&mut self, node: u32, state: StreamState) {
        match state {
            // Ready to be read: the program that asked can be told where.
            StreamState::Paused | StreamState::Streaming => {
                if let Some(reply) = self.reply.take() {
                    reply.send(Ok(Started {
                        node,
                        size: self.size,
                    }));
                }
            }
            StreamState::Error(error) => {
                if let Some(reply) = self.reply.take() {
                    reply.send(Err(error));
                }
                self.quit.quit();
            }
            StreamState::Unconnected | StreamState::Connecting => {}
        }
    }

    fn process(&mut self, stream: &pw::stream::Stream) {
        let picture = self
            .slot
            .lock()
            .unwrap_or_else(|gone| gone.into_inner())
            .take();
        let (Some(picture), Some(mut buffer)) = (picture, stream.dequeue_buffer()) else {
            return;
        };
        let Some(data) = buffer.datas_mut().first_mut() else {
            return;
        };
        let size = picture.pixels.len();
        let copying = &mut self.copying;
        let copied = data.data().map_or(0, |memory| {
            copying.time(size, || video::copy_into(memory, &picture.pixels))
        });
        let chunk = data.chunk_mut();
        *chunk.offset_mut() = 0;
        *chunk.stride_mut() = i32::try_from(picture.stride).unwrap_or(0);
        *chunk.size_mut() = u32::try_from(copied).unwrap_or(0);
    }
}
