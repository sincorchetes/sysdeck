//! Seeing the screen (`ext-image-copy-capture`): offered only to the portal, the program we
//! start for it, which asks the user before it shares anything. The pictures go into buffers
//! of the graphics card that the program hands over, and only when the screen changed.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sysdeck_compositor::backend::allocator::{Fourcc, Modifier};
use sysdeck_compositor::backend::drm::DrmNode;
use sysdeck_compositor::backend::renderer::gles::GlesRenderer;
use sysdeck_compositor::output::{Output, WeakOutput};
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle};
use sysdeck_compositor::utils::{Buffer, Size};
use sysdeck_compositor::wayland::image_capture_source::{
    ImageCaptureSource, ImageCaptureSourceHandler, OutputCaptureSourceHandler,
    OutputCaptureSourceState,
};
use sysdeck_compositor::wayland::image_copy_capture::{
    BufferConstraints, CaptureFailureReason, DmabufConstraints, Frame, ImageCopyCaptureHandler,
    ImageCopyCaptureState, Session, SessionRef,
};

use sysdeck_monitors::{Folders, capture};

pub mod pixels;

use crate::client::ClientState;
use crate::screen::render_node;
use crate::state::State;

const PORTAL: &str = "SYSDECK_WM_PORTAL";
/// A program asks for one frame at a time; this keeps a broken one from piling them up.
const MOST_WAITING: usize = 16;
/// The formats of eight bits for each color, the ones a stream of video is made of.
const FORMATS: [Fourcc; 4] = [
    Fourcc::Argb8888,
    Fourcc::Xrgb8888,
    Fourcc::Abgr8888,
    Fourcc::Xbgr8888,
];

/// The picture of a session that was last given: compared with the pictures drawn since.
struct Served(AtomicU64);

pub struct Capture {
    copy: ImageCopyCaptureState,
    // Held so the global stays announced.
    _outputs: OutputCaptureSourceState,
    /// What the card of the screen can draw into; none until the screen is open.
    dma: Option<DmabufConstraints>,
    sessions: Vec<Session>,
    waiting: Vec<(SessionRef, Frame)>,
    /// How many pictures of the screen were drawn: a frame waits for one it has not had.
    drawn: u64,
    /// How many sessions the bar was last told of.
    told: u64,
    /// The channel through which the portal gets the pixels of buffers it cannot read.
    pub pixels: Vec<pixels::PixelOut>,
}

impl Capture {
    pub fn new(display: &DisplayHandle) -> Self {
        Self {
            copy: ImageCopyCaptureState::new_with_filter::<State, _>(display, may_see),
            _outputs: OutputCaptureSourceState::new_with_filter::<State, _>(display, may_see),
            dma: None,
            sessions: Vec::new(),
            waiting: Vec::new(),
            // One more than any session has had, so the first frame is given at once.
            drawn: 1,
            told: 0,
            pixels: Vec::new(),
        }
    }

    /// The screen was drawn again.
    pub fn screen_drawn(&mut self) {
        self.drawn = self.drawn.saturating_add(1);
    }

    /// The frames that have a picture they have not had. None while there is nothing to wait
    /// for them.
    pub fn due(&mut self) -> Vec<(SessionRef, Frame)> {
        let drawn = self.drawn;
        let (due, waiting) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(session, _)| is_due(served(session).load(Ordering::Relaxed), drawn));
        self.waiting = waiting;
        due
    }

    /// Notes that the session was given the last picture.
    pub fn note_served(&self, session: &SessionRef) {
        served(session).store(self.drawn, Ordering::Relaxed);
    }

    /// What the card that draws the screen can draw into, once the renderer is known.
    ///
    /// `card` is the node of the card the compositor drives, for a renderer of
    /// software, which EGL gives no render node (and the kernel gives no dumb buffers on one):
    /// the pictures are then made on that card.
    pub fn offer(&mut self, renderer: &GlesRenderer, card: Option<PathBuf>) {
        self.dma = dma_of(renderer, card);
    }

    /// What pictures of this size in pixels are asked to be made of.
    pub fn constraints_of_size(&self, size: (i32, i32)) -> Option<BufferConstraints> {
        let size: Size<i32, Buffer> = size.into();
        Some(BufferConstraints {
            size,
            // No memory shared with the program: it would need `unsafe`.
            shm: Vec::new(),
            dma: Some(self.dma.clone()?),
        })
    }
}

/// Whether a client may see the screen: the portal and the recorder, unless the policy of the
/// administrator says that nothing does.
pub fn may_see(client: &sysdeck_compositor::reexports::wayland_server::Client) -> bool {
    crate::policy::current().screen_capture
        && client
            .get_data::<ClientState>()
            .is_some_and(ClientState::may_see_the_screen)
}

fn served(session: &SessionRef) -> &AtomicU64 {
    session
        .user_data()
        .insert_if_missing_threadsafe(|| Served(AtomicU64::new(0)));
    match session.user_data().get::<Served>() {
        Some(Served(value)) => value,
        // Inserted just above: this is only here so that no panic is possible.
        None => {
            static NEVER: AtomicU64 = AtomicU64::new(0);
            &NEVER
        }
    }
}

fn dma_of(renderer: &GlesRenderer, card: Option<PathBuf>) -> Option<DmabufConstraints> {
    let node = DrmNode::from_path(render_node(renderer).or(card)?).ok()?;
    let drawable = renderer.egl_context().dmabuf_render_formats().iter();
    let formats = group(drawable.map(|format| (format.code, format.modifier)));
    (!formats.is_empty()).then_some(DmabufConstraints { node, formats })
}

/// The formats a picture is made in, each with the modifiers it can be drawn with: only those
/// of eight bits for each color, the ones a stream of video is made of.
fn group(drawable: impl IntoIterator<Item = (Fourcc, Modifier)>) -> Vec<(Fourcc, Vec<Modifier>)> {
    let mut formats: Vec<(Fourcc, Vec<Modifier>)> = Vec::new();
    for (code, modifier) in drawable {
        if !FORMATS.contains(&code) {
            continue;
        }
        match formats.iter_mut().find(|(kept, _)| *kept == code) {
            Some((_, modifiers)) => modifiers.push(modifier),
            None => formats.push((code, vec![modifier])),
        }
    }
    formats
}

/// Whether a session that was given the picture of `served` has not had the one of `drawn`.
fn is_due(served: u64, drawn: u64) -> bool {
    served < drawn
}

/// The screen a source was made from, if it is still there.
pub fn output_of(source: &ImageCaptureSource) -> Option<Output> {
    source.user_data().get::<WeakOutput>()?.upgrade()
}

impl State {
    /// Starts the program that asks the user before the screen is shared: what
    /// `SYSDECK_WM_PORTAL` names, and nothing while it is not set (the portal is not there yet).
    pub fn start_portal(&mut self) {
        let Some(program) = env::var_os(PORTAL).filter(|name| !name.is_empty()) else {
            return;
        };
        if let Err(error) = self.start_with_pixels(&program, &[], ClientState::portal()) {
            eprintln!(
                "sysdeck-wm: could not start {}: {error}",
                program.to_string_lossy()
            );
        }
    }

    /// Starts a program of the session that sees the screen, with a channel of pixels as its
    /// output (`sysdeck-pixels`), which only it holds.
    pub fn start_with_pixels(
        &mut self,
        program: &OsStr,
        arguments: &[OsString],
        client: ClientState,
    ) -> io::Result<Client> {
        let (ours, theirs) = UnixStream::pair()?;
        let client = self.start_session_program_with(program, arguments, client, Some(theirs))?;
        let out = pixels::PixelOut::start(ours, client.id())?;
        // The channels of the programs that ended are not kept.
        self.capture.pixels.retain(pixels::PixelOut::is_open);
        self.capture.pixels.push(out);
        Ok(client)
    }
}

impl ImageCaptureSourceHandler for State {}

impl OutputCaptureSourceHandler for State {
    fn output_capture_source_state(&mut self) -> &mut OutputCaptureSourceState {
        &mut self.capture._outputs
    }

    fn output_source_created(&mut self, source: ImageCaptureSource, output: &Output) {
        source
            .user_data()
            .insert_if_missing_threadsafe(|| output.downgrade());
    }
}

impl ImageCopyCaptureHandler for State {
    fn image_copy_capture_state(&mut self) -> &mut ImageCopyCaptureState {
        &mut self.capture.copy
    }

    fn capture_constraints(&mut self, source: &ImageCaptureSource) -> Option<BufferConstraints> {
        let subject = subject_of(self, source)?;
        let (_, size) = self.subject_pixels(&subject)?;
        self.capture.constraints_of_size(size)
    }

    fn new_session(&mut self, session: Session) {
        self.capture.sessions.push(session);
    }

    fn frame(&mut self, session: &SessionRef, frame: Frame) {
        if self.capture.waiting.len() >= MOST_WAITING {
            frame.fail(CaptureFailureReason::Unknown);
            return;
        }
        self.capture.waiting.push((session.clone(), frame));
    }

    fn session_destroyed(&mut self, session: SessionRef) {
        self.capture.sessions.retain(|kept| *kept != session);
    }
}

impl Capture {
    /// How many sessions of capture are open.
    fn open(&self) -> u64 {
        u64::try_from(self.sessions.len()).unwrap_or(u64::MAX)
    }
}

impl State {
    /// Says, in the folder of the session, how many sessions of capture are open, when that
    /// changed: the bar shows that the screen is being seen.
    pub fn tell_capture(&mut self) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            self.tell_capture_in(&folders);
        }
    }

    fn tell_capture_in(&mut self, folders: &Folders) {
        let open = self.capture.open();
        if open == self.capture.told {
            return;
        }
        self.capture.told = open;
        if let Err(error) = capture::set(folders, open) {
            eprintln!("sysdeck-wm: could not tell that the screen is seen: {error}");
        }
    }
}

mod subject;

pub use subject::{Subject, pointer_in_window, subject_of};

#[cfg(test)]
mod tests;
