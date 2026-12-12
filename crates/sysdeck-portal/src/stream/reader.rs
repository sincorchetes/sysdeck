//! A program that reads the stream the way a recorder or a browser would, to see that what
//! the compositor drew is what arrives, and that it follows a change of size. Only for the
//! tests.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use pipewire as pw;
use pw::context::ContextRc;
use pw::main_loop::MainLoopRc;
use pw::properties::properties;
use pw::spa::param::ParamType;
use pw::spa::param::video::VideoInfoRaw;
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value};
use pw::spa::sys;
use pw::spa::utils::{Choice, ChoiceEnum, ChoiceFlags, Direction, Id, Rectangle};
use pw::stream::{StreamFlags, StreamRc, StreamState};

/// A picture that arrived, with the size the stream had said it would be.
#[derive(Debug, PartialEq, Eq)]
pub struct Got {
    pub first_byte: u8,
    pub size: u32,
    pub stride: i32,
    /// Width and height as negotiated when it came.
    pub screen: (u32, u32),
}

/// What the reader of the test is told while it reads.
struct Reading {
    screen: (u32, u32),
    got: mpsc::Sender<Got>,
    quit: MainLoopRc,
}

/// Starts reading on a thread of its own. `ready` says when it can be linked; every picture
/// goes to `got`, and the thread ends when nobody receives them any more.
pub fn read(socket: PathBuf, ready: mpsc::Sender<()>, got: mpsc::Sender<Got>) -> JoinHandle<()> {
    thread::spawn(move || {
        if let Err(error) = run(&socket, &ready, got) {
            eprintln!("the reader of the test ended: {error}");
        }
    })
}

/// A format for BGRx of any size up to 4096 by 4096: what comes is what the stream says.
fn any_size() -> Option<Vec<u8>> {
    let property = |key, value| Property {
        key,
        flags: PropertyFlags::empty(),
        value,
    };
    let size = Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Range {
            default: Rectangle {
                width: 64,
                height: 32,
            },
            min: Rectangle {
                width: 1,
                height: 1,
            },
            max: Rectangle {
                width: 4096,
                height: 4096,
            },
        },
    );
    let object = Object {
        type_: sys::SPA_TYPE_OBJECT_Format,
        id: sys::SPA_PARAM_EnumFormat,
        properties: vec![
            property(
                sys::SPA_FORMAT_mediaType,
                Value::Id(Id(sys::SPA_MEDIA_TYPE_video)),
            ),
            property(
                sys::SPA_FORMAT_mediaSubtype,
                Value::Id(Id(sys::SPA_MEDIA_SUBTYPE_raw)),
            ),
            property(
                sys::SPA_FORMAT_VIDEO_format,
                Value::Id(Id(sys::SPA_VIDEO_FORMAT_BGRx)),
            ),
            property(
                sys::SPA_FORMAT_VIDEO_size,
                Value::Choice(ChoiceValue::Rectangle(size)),
            ),
        ],
    };
    let written =
        PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(object));
    Some(written.ok()?.0.into_inner())
}

fn run(
    socket: &Path,
    ready: &mpsc::Sender<()>,
    got: mpsc::Sender<Got>,
) -> Result<(), Box<dyn Error>> {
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
    let reading = Reading {
        screen: (0, 0),
        got,
        quit: mainloop.clone(),
    };
    let ready = ready.clone();
    let _listener = stream
        .add_local_listener_with_user_data(reading)
        .state_changed(move |_, _, _, state| {
            if state == StreamState::Paused {
                let _ = ready.send(());
            }
        })
        .param_changed(|_, reading, id, param| {
            let (Some(param), true) = (param, id == ParamType::Format.as_raw()) else {
                return;
            };
            let mut info = VideoInfoRaw::new();
            if info.parse(param).is_ok() {
                let size = info.size();
                reading.screen = (size.width, size.height);
            }
        })
        .process(|stream, reading| {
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
            if size == 0 {
                return;
            }
            let picture = Got {
                first_byte,
                size,
                stride,
                screen: reading.screen,
            };
            if reading.got.send(picture).is_err() {
                reading.quit.quit();
            }
        })
        .register()?;
    let format = any_size().ok_or("no format")?;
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
