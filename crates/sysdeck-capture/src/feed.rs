//! A screen followed over time: the session and the buffer are made once and every picture
//! reuses them. Waiting for the compositor can be given up at any moment, so that a screen that
//! does not change cannot keep a closed share alive.

use std::error::Error;
use std::io;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, Ordering};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::Timespec;
use sysdeck_client_toolkit::reexports::client::Proxy;
use sysdeck_client_toolkit::reexports::client::backend::WaylandError;
use sysdeck_client_toolkit::reexports::client::protocol::wl_buffer::WlBuffer;
use sysdeck_client_toolkit::reexports::protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags;
use sysdeck_wayland::image_copy_capture::{Session, Source};

use super::choose::best;
use super::gpu::{Buffer, Card};
use super::pixels::PixelChannel;
use super::seen::{Ended, Seen};
use super::{Capturer, Picture, Probe};

/// How long to wait for the compositor before looking at whether to give up.
const LOOK_AGAIN: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};

/// How long the list of what may be shared waits for the compositor before looking at whether
/// to stop. It is told at once when the compositor says something: this only bounds how late
/// a stop is seen, and a shorter wait would wake the portal that many times a second for nothing.
const IDLE_LOOK: Timespec = Timespec {
    tv_sec: 5,
    tv_nsec: 0,
};

/// What the pictures of a feed are like, which does not change while it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    pub width: u32,
    pub height: u32,
    /// The `fourcc` code of the format of each pixel.
    pub format: u32,
    pub stride: u32,
}

/// The capturer that a feed works over; once the feed has let go of everything it made, what was
/// told the compositor is sent (so a share that is closed does not linger).
struct Flushing<'c>(&'c mut Capturer);

impl std::ops::Deref for Flushing<'_> {
    type Target = Capturer;

    fn deref(&self) -> &Capturer {
        self.0
    }
}

impl std::ops::DerefMut for Flushing<'_> {
    fn deref_mut(&mut self) -> &mut Capturer {
        self.0
    }
}

impl Drop for Flushing<'_> {
    fn drop(&mut self) {
        // Only fails if the connection is gone, and then there is nothing to tell.
        let _ = self.0.queue.flush();
    }
}

pub struct Feed<'c> {
    // The order is the order they are let go: the session before its source, and the capturer, which
    // sends it all, last.
    session: Session,
    /// Kept until the feed ends, as before: what the session was made of.
    _source: Source,
    buffer: Buffer,
    wl_buffer: WlBuffer,
    /// The channel the pixels come through, and the number of the buffer in it, when the
    /// compositor reads the buffer back because it cannot be read here.
    remote: Option<(PixelChannel, u32)>,
    /// What reading each picture from the card costs (`SYSDECK_CAPTURE_TIMINGS`).
    reading: Probe,
    capturer: Flushing<'c>,
}

impl Capturer {
    /// Starts following a screen. `stop` gives up the wait for the compositor, with an error.
    pub fn open(
        &mut self,
        screen: usize,
        pointer: bool,
        stop: &AtomicBool,
    ) -> Result<Feed<'_>, Box<dyn Error>> {
        let qh = self.queue.handle();
        let output = self.seen.output(screen).ok_or("there is no such screen")?;
        let source = self.capture.source_of_output(output, &qh);
        self.open_source(source, pointer, stop)
    }

    /// Starts following a window, by the identifier the compositor gave it in its list. The
    /// pictures are of the window alone, and as big as it is.
    pub fn open_window(
        &mut self,
        identifier: &str,
        pointer: bool,
        stop: &AtomicBool,
    ) -> Result<Feed<'_>, Box<dyn Error>> {
        let qh = self.queue.handle();
        let handle = self
            .seen
            .windows
            .handle_of(identifier)
            .ok_or("there is no such window")?;
        let source = self
            .capture
            .source_of_window(handle, &qh)
            .ok_or("the compositor does not let this program see a window")?;
        self.open_source(source, pointer, stop)
    }

    fn open_source(
        &mut self,
        source: Source,
        pointer: bool,
        stop: &AtomicBool,
    ) -> Result<Feed<'_>, Box<dyn Error>> {
        let qh = self.queue.handle();
        // The pointer is asked of the compositor, which draws it where it is the one that draws it.
        let session = self.capture.create_session(&source, pointer, (), &qh);
        self.seen.start_session();
        if !self.dispatch_until(Seen::constraints_done, stop)? {
            return Err("the capture was stopped".into());
        }
        let (width, height) = self.seen.buffer_size();
        let offer = best(self.seen.offers()).ok_or("no format of the screen can be read")?;
        let device = self
            .seen
            .device()
            .ok_or("the compositor did not say which card draws")?;
        let buffer = Card::open(device)?.make_for(width, height, offer, self.pixels.is_some())?;
        let params = self.seen.dmabuf.create_params(&qh)?;
        params.add(
            buffer.fd.as_fd(),
            0,
            buffer.offset,
            buffer.stride,
            buffer.modifier,
        );
        let (wl_buffer, params) = params.create_immed(
            i32::try_from(width)?,
            i32::try_from(height)?,
            buffer.format,
            Flags::empty(),
            &qh,
        );
        params.destroy();
        let remote = self.pixels.clone().filter(|_| buffer.remote);
        let remote = match remote {
            Some(channel) => {
                let id = wl_buffer.id().protocol_id();
                channel.want(id)?;
                Some((channel, id))
            }
            None => None,
        };
        Ok(Feed {
            session,
            _source: source,
            buffer,
            wl_buffer,
            remote,
            reading: Probe::new("read from the card"),
            capturer: Flushing(self),
        })
    }

    /// Answers the compositor until `done` is true. False if `stop` was set first.
    fn dispatch_until(
        &mut self,
        done: impl Fn(&Seen) -> bool,
        stop: &AtomicBool,
    ) -> Result<bool, Box<dyn Error>> {
        loop {
            self.queue.dispatch_pending(&mut self.seen)?;
            if self.seen.session_stopped() {
                return Err("the compositor stopped the capture".into());
            }
            if done(&self.seen) {
                return Ok(true);
            }
            if stop.load(Ordering::Relaxed) {
                return Ok(false);
            }
            self.listen_once(&LOOK_AGAIN)?;
        }
    }

    /// Sends what is waiting and reads what the compositor sent, for at most `wait`: nothing
    /// is waited for without a limit.
    fn listen_once(&mut self, wait: &Timespec) -> Result<(), Box<dyn Error>> {
        // A full socket is not a failure: what was not sent goes at the next turn.
        patient(self.queue.flush())?;
        if let Some(guard) = self.queue.prepare_read() {
            let readable = {
                let fd = guard.connection_fd();
                let mut fds = [PollFd::new(&fd, PollFlags::IN)];
                poll(&mut fds, Some(wait))?;
                fds.iter().any(|fd| fd.revents().contains(PollFlags::IN))
            };
            if readable {
                // What was there may be gone by now: nothing is lost, it is waited for again.
                patient(guard.read().map(|_| ()))?;
            }
        }
        Ok(())
    }

    /// Takes in what the compositor said since the last time, for at most a moment, so that
    /// the screens and windows listed are the ones there are.
    pub fn keep_up(&mut self) -> Result<(), Box<dyn Error>> {
        self.queue.dispatch_pending(&mut self.seen)?;
        self.listen_once(&IDLE_LOOK)?;
        self.queue.dispatch_pending(&mut self.seen)?;
        Ok(())
    }
}

impl Feed<'_> {
    pub fn spec(&self) -> Spec {
        Spec {
            width: self.buffer.width,
            height: self.buffer.height,
            format: self.buffer.format,
            stride: self.buffer.rows(),
        }
    }

    /// The next picture: it waits until the screen changed.
    pub fn next(&mut self, stop: &AtomicBool) -> Result<Next, Box<dyn Error>> {
        let qh = self.capturer.queue.handle();
        let (width, height) = (
            i32::try_from(self.buffer.width)?,
            i32::try_from(self.buffer.height)?,
        );
        self.capturer.seen.start_frame();
        let frame = self
            .session
            .capture(&self.wl_buffer, (width, height), (), &qh);
        let finished = self
            .capturer
            .dispatch_until(|seen| seen.ended().is_some(), stop);
        drop(frame);
        if !finished? {
            return Ok(Next::Stopped);
        }
        match self.capturer.seen.ended() {
            Some(Ended::Ready) => self.ready(stop),
            Some(Ended::Resized) => Ok(Next::Resized),
            Some(Ended::Failed(reason)) => {
                Err(format!("the compositor gave no picture: {reason}").into())
            }
            None => Ok(Next::Stopped),
        }
    }
}

/// What asking for a picture came to.
pub enum Next {
    Picture(Picture),
    /// `stop` was set while waiting.
    Stopped,
    /// The screen is not the size of the buffer: open it again to follow it.
    Resized,
}

impl Drop for Feed<'_> {
    fn drop(&mut self) {
        if let Some((channel, id)) = &self.remote {
            channel.forget(*id);
        }
        // The rest is let go field by field, in order, and the capturer sends it (`Flushing`).
        self.wl_buffer.destroy();
    }
}

/// A socket that has nothing to give or no room to take yet is to be tried again, not an error.
fn patient(result: Result<(), WaylandError>) -> Result<(), WaylandError> {
    match result {
        Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
        other => other,
    }
}

mod ready;

#[cfg(test)]
mod tests;
