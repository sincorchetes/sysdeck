//! A program that reads the stream the way a recorder or a browser would, to see that what
//! the compositor drew is what arrives. Only for the tests.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use pipewire as pw;
use pw::context::ContextRc;
use pw::main_loop::MainLoopRc;
use pw::properties::properties;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;
use pw::stream::{StreamFlags, StreamRc, StreamState};

use super::video;
use crate::capture::Spec;

/// The first picture that arrived.
#[derive(Debug, PartialEq, Eq)]
pub struct Got {
    pub first_byte: u8,
    pub size: u32,
    pub stride: i32,
}

/// Starts reading on a thread of its own. `ready` says when it can be linked; `got` carries
/// the first picture, after which the thread ends.
pub fn read_one(
    socket: PathBuf,
    spec: Spec,
    ready: mpsc::Sender<()>,
    got: mpsc::Sender<Got>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        if let Err(error) = read(&socket, &spec, &ready, &got) {
            eprintln!("the reader of the test ended: {error}");
        }
    })
}

fn read(
    socket: &Path,
    spec: &Spec,
    ready: &mpsc::Sender<()>,
    got: &mpsc::Sender<Got>,
) -> Result<(), Box<dyn std::error::Error>> {
    pw::init();
    let mainloop = MainLoopRc::new(None)?;
    let context = ContextRc::new(&mainloop, None)?;
    let remote = properties! { *pw::keys::REMOTE_NAME => socket.to_string_lossy().as_ref() };
    let core = context.connect_rc(Some(remote))?;
    let stream = StreamRc::new(
        core,
        "test reader",
        properties! {
            *pw::keys::NODE_NAME => "test-reader",
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;
    let (ready, got, quit) = (ready.clone(), got.clone(), mainloop.clone());
    let _listener = stream
        .add_local_listener_with_user_data(())
        .state_changed(move |_, _, _, state| {
            if state == StreamState::Paused {
                let _ = ready.send(());
            }
        })
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (size, stride) = (data.chunk().size(), data.chunk().stride());
            let first_byte = data
                .data()
                .and_then(|memory| memory.first().copied())
                .unwrap_or(0);
            if size > 0 {
                let _ = got.send(Got {
                    first_byte,
                    size,
                    stride,
                });
                quit.quit();
            }
        })
        .register()?;
    let format = video::format_param(spec).ok_or("no format")?;
    let mut params = [Pod::from_bytes(&format).ok_or("a format that cannot be said")?];
    stream.connect(
        Direction::Input,
        None,
        StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    mainloop.run();
    Ok(())
}
