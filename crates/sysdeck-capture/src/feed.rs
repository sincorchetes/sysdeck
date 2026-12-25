//! A screen followed over time: the session and the buffer are made once and every picture
//! reuses them. Waiting for the compositor can be given up at any moment, so that a screen that
//! does not change cannot keep a closed share alive.

use std::error::Error;
use std::io;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, Ordering};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::Timespec;
use sysdeck_client_toolkit::image_copy_capture::ImageCopyCaptureState;
use sysdeck_client_toolkit::reexports::client::Proxy;
use sysdeck_client_toolkit::reexports::client::backend::WaylandError;
use sysdeck_client_toolkit::reexports::client::protocol::wl_buffer::WlBuffer;
use sysdeck_client_toolkit::reexports::protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use sysdeck_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::Options;
use sysdeck_client_toolkit::reexports::protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1;
use sysdeck_client_toolkit::reexports::protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags;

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

pub struct Feed<'c> {
    capturer: &'c mut Capturer,
    source: ExtImageCaptureSourceV1,
    session: ExtImageCopyCaptureSessionV1,
    buffer: Buffer,
    wl_buffer: WlBuffer,
    /// The channel the pixels come through, and the number of the buffer in it, when the
    /// compositor reads the buffer back because it cannot be read here.
    remote: Option<(PixelChannel, u32)>,
    /// What reading each picture from the card costs (`SYSDECK_CAPTURE_TIMINGS`).
    reading: Probe,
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
        let source = self.capture.create_output_source(output, &qh);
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
            .create_window_source(handle, &qh)
            .ok_or("the compositor does not let this program see a window")?;
        self.open_source(source, pointer, stop)
    }

    fn open_source(
        &mut self,
        source: ExtImageCaptureSourceV1,
        pointer: bool,
        stop: &AtomicBool,
    ) -> Result<Feed<'_>, Box<dyn Error>> {
        let qh = self.queue.handle();
        // Asked of the compositor, which draws it where it is the one that draws the pointer.
        let options = if pointer {
            Options::PaintCursors
        } else {
            Options::empty()
        };
        let session = self.capture.create_session(&source, options, &qh);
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
        let params = self.dmabuf.create_params(&qh, ());
        let (high, low) = split_modifier(buffer.modifier);
        params.add(
            buffer.fd.as_fd(),
            0,
            buffer.offset,
            buffer.stride,
            high,
            low,
        );
        let wl_buffer = params.create_immed(
            i32::try_from(width)?,
            i32::try_from(height)?,
            buffer.format,
            Flags::empty(),
            &qh,
            (),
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
            capturer: self,
            source,
            session,
            buffer,
            wl_buffer,
            remote,
            reading: Probe::new("read from the card"),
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
        let frame = ImageCopyCaptureState::create_frame(&self.session, &qh);
        frame.attach_buffer(&self.wl_buffer);
        frame.damage_buffer(0, 0, width, height);
        frame.capture();
        let finished = self
            .capturer
            .dispatch_until(|seen| seen.ended().is_some(), stop);
        frame.destroy();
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
        self.wl_buffer.destroy();
        self.session.destroy();
        self.source.destroy();
        // Only fails if the connection is gone, and then there is nothing to tell.
        let _ = self.capturer.queue.flush();
    }
}

/// The two halves of a modifier, high first, as `linux-dmabuf` takes them.
fn split_modifier(modifier: u64) -> (u32, u32) {
    let half = |bits: u64| u32::try_from(bits).unwrap_or_default();
    (half(modifier >> 32), half(modifier & 0xffff_ffff))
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
