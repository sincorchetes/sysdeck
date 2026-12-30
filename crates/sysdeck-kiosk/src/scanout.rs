//! The picture of the client on the screen: two dumb buffers, the damaged part copied into the
//! one that is not shown, and a page flip. No GL, no EGL, no GBM.

use std::io;
use std::time::{Duration, Instant};

use drm::buffer::DrmFourcc;
use drm::control::dumbbuffer::{DumbBuffer, DumbMapping};
use drm::control::{Device as ControlDevice, Event, PageFlipFlags, crtc, framebuffer};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::flips::Flips;
use crate::frame::History;
use crate::output::Output;
use crate::step::during;
use sysdeck_kiosk_wayland::damage::{Rect, copy_rect};

/// How long the card has to answer a page flip.
const FLIP_TIMEOUT: Duration = Duration::from_secs(1);
const BITS_PER_PIXEL: u32 = 32;
const DEPTH: u32 = 24;

struct Slot {
    /// The buffer, mapped again at each frame; `None` when the mapping is kept.
    buffer: Option<DumbBuffer>,
    /// The mapping, kept for the life of the process (`keep_mapping`).
    kept: Option<DumbMapping<'static>>,
    pitch: usize,
    framebuffer: framebuffer::Handle,
}

pub struct DumbScanout<D: ControlDevice> {
    card: D,
    output: Output,
    size: (u32, u32),
    slots: Vec<Slot>,
    front: usize,
    flip_pending: bool,
    modeset: bool,
    history: History,
    flips: Flips<crtc::Handle>,
}

impl<D: ControlDevice> DumbScanout<D> {
    /// With `keep_mapping` the two buffers are mapped once and live as long as the process (the
    /// kernel frees them when it ends): the mapping borrows the buffer, so a mapping that is kept
    /// needs a buffer that is never dropped, and that is how it is done in safe Rust.
    pub fn new(card: D, output: Output, keep_mapping: bool) -> io::Result<Self> {
        let (w, h) = output.mode.size();
        let size = (u32::from(w), u32::from(h));
        let mut slots = Vec::with_capacity(2);
        for _ in 0..2 {
            let buffer = card
                .create_dumb_buffer(size, DrmFourcc::Xrgb8888, BITS_PER_PIXEL)
                .map_err(during("create a dumb buffer"))?;
            let framebuffer = card
                .add_framebuffer(&buffer, DEPTH, BITS_PER_PIXEL)
                .map_err(during("add a framebuffer"))?;
            let pitch =
                usize::try_from(drm::buffer::Buffer::pitch(&buffer)).map_err(|_| missing())?;
            let (buffer, kept) = if keep_mapping {
                let leaked: &'static mut DumbBuffer = Box::leak(Box::new(buffer));
                let kept = card
                    .map_dumb_buffer(leaked)
                    .map_err(during("map a dumb buffer"))?;
                (None, Some(kept))
            } else {
                (Some(buffer), None)
            };
            slots.push(Slot {
                buffer,
                kept,
                pitch,
                framebuffer,
            });
        }
        Ok(Self {
            card,
            output,
            size,
            slots,
            front: 0,
            flip_pending: false,
            modeset: false,
            history: History::default(),
            flips: Flips::default(),
        })
    }

    /// Shares the flips that are read with the other scanouts of the same card.
    pub fn sharing(mut self, flips: Flips<crtc::Handle>) -> Self {
        self.flips = flips;
        self
    }

    /// Shows `src` (XRGB8888, `stride` bytes a row) with `damage` changed since the last call, and
    /// says how long the copy took (the wait for the page flip of the frame before is not in it).
    pub fn present(&mut self, src: &[u8], stride: usize, damage: &[Rect]) -> io::Result<Duration> {
        if self.flip_pending {
            self.wait_for_flip()?;
        }
        let copy_started = Instant::now();
        let back = self.front ^ 1;
        let rects = self.history.next(damage, self.size);
        let size = self.size;
        let slot = self.slots.get_mut(back).ok_or_else(missing)?;
        let pitch = slot.pitch;
        if let Some(kept) = slot.kept.as_mut() {
            copy_all(src, stride, kept, pitch, size, &rects)?;
        } else {
            let buffer = slot.buffer.as_mut().ok_or_else(missing)?;
            let mut mapping = self
                .card
                .map_dumb_buffer(buffer)
                .map_err(during("map a dumb buffer"))?;
            copy_all(src, stride, &mut mapping, pitch, size, &rects)?;
        }
        let copied = copy_started.elapsed();
        self.show(back)?;
        Ok(copied)
    }

    fn show(&mut self, back: usize) -> io::Result<()> {
        let framebuffer = self.slots.get(back).ok_or_else(missing)?.framebuffer;
        let Output {
            connector,
            crtc,
            mode,
            ..
        } = &self.output;
        if self.modeset {
            self.card
                .page_flip(*crtc, framebuffer, PageFlipFlags::EVENT, None)
                .map_err(during("page flip"))?;
            self.flip_pending = true;
        } else {
            self.card
                .set_crtc(*crtc, Some(framebuffer), (0, 0), &[*connector], Some(*mode))
                .map_err(during(
                    "set the mode (the card must be free: no other program may be showing on it)",
                ))?;
            self.modeset = true;
        }
        self.front = back;
        Ok(())
    }

    fn wait_for_flip(&mut self) -> io::Result<()> {
        let deadline = Instant::now()
            .checked_add(FLIP_TIMEOUT)
            .ok_or_else(missing)?;
        loop {
            // Another scanout of the card may have read this flip already.
            if self.flips.take(self.output.crtc) {
                self.flip_pending = false;
                return Ok(());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the page flip never came",
                ));
            }
            let timeout = Timespec {
                tv_sec: i64::try_from(left.as_secs()).unwrap_or(0),
                tv_nsec: i64::from(left.subsec_nanos()),
            };
            let fd = self.card.as_fd();
            let mut fds = [PollFd::new(&fd, PollFlags::IN)];
            if poll(&mut fds, Some(&timeout))
                .map_err(io::Error::from)
                .map_err(during("wait for the page flip"))?
                == 0
            {
                continue;
            }
            let events = self
                .card
                .receive_events()
                .map_err(during("read the events of the card"))?;
            let flipped = events.filter_map(|event| match event {
                Event::PageFlip(flip) => Some(flip.crtc),
                _ => None,
            });
            if self.flips.sort_out(flipped, self.output.crtc) {
                self.flip_pending = false;
                return Ok(());
            }
        }
    }
}

impl<D: ControlDevice> Drop for DumbScanout<D> {
    fn drop(&mut self) {
        for slot in &mut self.slots {
            let _ = self.card.destroy_framebuffer(slot.framebuffer);
            if let Some(buffer) = slot.buffer.take() {
                let _ = self.card.destroy_dumb_buffer(buffer);
            }
        }
    }
}

fn copy_all(
    src: &[u8],
    stride: usize,
    dst: &mut [u8],
    pitch: usize,
    size: (u32, u32),
    rects: &[Rect],
) -> io::Result<()> {
    for rect in rects {
        copy_rect(src, stride, dst, pitch, size, *rect)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "buffer too small"))?;
    }
    Ok(())
}

fn missing() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "no buffer for the scanout")
}

impl<D: ControlDevice> crate::bench::Screen for DumbScanout<D> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn refresh_hz(&self) -> u32 {
        self.output.mode.vrefresh()
    }

    fn present(&mut self, src: &[u8], stride: usize, damage: &[Rect]) -> io::Result<Duration> {
        Self::present(self, src, stride, damage)
    }
}
