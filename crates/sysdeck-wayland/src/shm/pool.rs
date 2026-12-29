// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The memory that a program draws into, and the buffers that are made of it.

use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::ShmEvents;
use super::slots::Slots;

/// The most bytes of one picture: 256 MiB is far more than a screen of 8K.
pub const MOST_BUFFER: usize = 256 * 1024 * 1024;

/// The most bytes of the memory of a pool.
pub const MOST_POOL: usize = 1024 * 1024 * 1024;

/// The formats that every compositor has (four bytes for each pixel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// With alpha, which is premultiplied.
    Argb8888,
    /// With no alpha: the fourth byte is not looked at.
    Xrgb8888,
}

impl PixelFormat {
    pub(super) fn wire(self) -> Format {
        match self {
            Self::Argb8888 => Format::Argb8888,
            Self::Xrgb8888 => Format::Xrgb8888,
        }
    }
}

/// Why a picture could not be made.
#[derive(Debug)]
pub enum Error {
    /// A width or a height that is not positive, or a row shorter than the pixels in it.
    Size,
    /// A picture of more than `MOST_BUFFER` bytes.
    TooBig,
    /// The pool would be of more than `MOST_POOL` bytes: the compositor holds too many pictures.
    Full,
    /// The memory could not be made or written.
    Memory(std::io::Error),
    /// The compositor still has the buffer: writing into it would show half of two pictures.
    Busy,
    /// The buffer is not of this pool, or the bytes do not fit in it.
    Outside,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Size => f.write_str("a picture is at least one pixel wide and high"),
            Self::TooBig => f.write_str("the picture is bigger than a program draws"),
            Self::Full => f.write_str("the compositor holds too many pictures of this program"),
            Self::Memory(error) => write!(f, "the memory of the picture: {error}"),
            Self::Busy => f.write_str("the compositor still has the picture"),
            Self::Outside => f.write_str("what is written is not inside the picture"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Memory(error)
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // What was written whole is still good if the holder panicked.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The memory of a picture that is being drawn: it is the program's own, and goes to the compositor
/// with `Pool::submit`.
pub struct Canvas {
    pixels: Vec<u8>,
    size: (i32, i32),
    stride: i32,
    format: PixelFormat,
}

impl Canvas {
    /// The pixels, a row after the other, each row of `stride` bytes. They start as zero.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }
}

/// A pool of memory that pictures are made in.
pub struct Pool {
    pub(super) shared: Arc<Mutex<Slots>>,
    pub(super) file: File,
    pub(super) object: WlShmPool,
    pub(super) size: usize,
    /// The most bytes that the memory may have (`MOST_POOL`, or less in a test).
    pub(super) most: usize,
    /// The memory of the last picture, kept so that the next does not ask for more.
    spare: Vec<u8>,
}

impl Pool {
    pub(super) fn new<D>(shm: &WlShm, size: usize, queue: &QueueHandle<D>) -> Result<Self, Error>
    where
        D: Dispatch<WlShmPool, ()> + 'static,
    {
        let size = size.clamp(1, MOST_POOL);
        let file = File::from(
            memfd_create("sysdeck-shm", MemfdFlags::CLOEXEC).map_err(std::io::Error::from)?,
        );
        file.set_len(u64::try_from(size).map_err(|_| Error::TooBig)?)?;
        let object = shm.create_pool(
            file.as_fd(),
            i32::try_from(size).map_err(|_| Error::TooBig)?,
            queue,
            (),
        );
        Ok(Self {
            shared: Arc::default(),
            file,
            object,
            size,
            most: MOST_POOL,
            spare: Vec::new(),
        })
    }

    /// The memory for a picture of `width` by `height` pixels, a row of `stride` bytes each.
    pub fn canvas(
        &mut self,
        width: i32,
        height: i32,
        stride: i32,
        format: PixelFormat,
    ) -> Result<Canvas, Error> {
        let row = width.checked_mul(4).ok_or(Error::TooBig)?;
        if width <= 0 || height <= 0 || stride < row {
            return Err(Error::Size);
        }
        let len = Self::len_of(stride, height)?;
        let mut pixels = std::mem::take(&mut self.spare);
        pixels.clear();
        pixels.resize(len, 0);
        Ok(Canvas {
            pixels,
            size: (width, height),
            stride,
            format,
        })
    }

    pub(super) fn len_of(stride: i32, height: i32) -> Result<usize, Error> {
        let len = usize::try_from(stride)
            .ok()
            .zip(usize::try_from(height).ok())
            .and_then(|(stride, height)| stride.checked_mul(height))
            .ok_or(Error::TooBig)?;
        if len > MOST_BUFFER {
            return Err(Error::TooBig);
        }
        Ok(len)
    }

    /// Writes the picture into the memory that the compositor reads, and makes the buffer.
    pub fn submit<D>(&mut self, canvas: Canvas, queue: &QueueHandle<D>) -> Result<Buffer, Error>
    where
        D: Dispatch<WlBuffer, BufferData> + 'static,
    {
        let Canvas {
            pixels,
            size,
            stride,
            format,
        } = canvas;
        let len = pixels.len();
        let (place, offset) = self.room_for(len)?;
        self.file
            .write_all_at(&pixels, u64::try_from(offset).map_err(|_| Error::TooBig)?)?;
        self.spare = pixels;
        let object = self.object.create_buffer(
            i32::try_from(offset).map_err(|_| Error::TooBig)?,
            size.0,
            size.1,
            stride,
            format.wire(),
            queue,
            BufferData {
                shared: Arc::clone(&self.shared),
                place,
            },
        );
        Ok(Buffer {
            object,
            shared: Arc::clone(&self.shared),
            place,
        })
    }

    /// A part of the memory of `len` bytes that nobody uses: one that was given back, or a new one at
    /// the end, for which the pool grows.
    pub(super) fn room_for(&mut self, len: usize) -> Result<(usize, usize), Error> {
        let mut slots = lock(&self.shared);
        if let Some(found) = slots.reuse(len) {
            return Ok(found);
        }
        let needed = slots.end().checked_add(len).ok_or(Error::Full)?;
        if needed > self.most {
            return Err(Error::Full);
        }
        if needed > self.size {
            let size = needed.max(self.size.saturating_mul(2)).min(self.most);
            self.file
                .set_len(u64::try_from(size).map_err(|_| Error::Full)?)?;
            self.object
                .resize(i32::try_from(size).map_err(|_| Error::Full)?);
            self.size = size;
        }
        Ok(slots.append(len))
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // The buffers that were made keep the memory that they need: the compositor has its own
        // handle on the file.
        self.object.destroy();
    }
}

/// The user data of a buffer: where its memory is in the pool, and the table that says who uses it.
pub struct BufferData {
    pub(super) shared: Arc<Mutex<Slots>>,
    pub(super) place: usize,
}

/// A picture, made. Dropping it lets go of it; its memory is used again once the compositor, if it
/// has it, lets it go too.
pub struct Buffer {
    pub(super) object: WlBuffer,
    pub(super) shared: Arc<Mutex<Slots>>,
    pub(super) place: usize,
}

impl Buffer {
    /// Puts the picture on `surface` (which is committed by the program, with its damage).
    pub fn attach_to(&self, surface: &WlSurface) {
        lock(&self.shared).attached(self.place);
        surface.attach(Some(&self.object), 0, 0);
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        if lock(&self.shared).dropped(self.place) {
            self.object.destroy();
        }
    }
}

impl<D> Dispatch<WlBuffer, BufferData, D> for ShmEvents
where
    D: Dispatch<WlBuffer, BufferData>,
{
    fn event(
        _: &mut D,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        data: &BufferData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if matches!(event, wl_buffer::Event::Release) && lock(&data.shared).released(data.place) {
            buffer.destroy();
        }
    }
}
