// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A buffer that the program keeps and writes into again, a part at a time. `Pool::submit` writes a
//! whole picture and makes a new buffer each time; a program that repaints a few rows of a large
//! surface (the login screen of the kiosk) makes the buffer once and writes only the rows that
//! changed, which is what the card is asked for in the end (`docs/design/kiosk.md`).
//!
//! There is no mapped memory and no `unsafe`: the memory of the pool is a file, and a part of it is
//! written with `pwrite`.

use std::os::unix::fs::FileExt;
use std::sync::Arc;

use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::{Dispatch, QueueHandle};

use super::pool::{Buffer, BufferData, Error, PixelFormat, Pool, lock};

impl Pool {
    /// A buffer of `width` by `height` pixels, a row of `stride` bytes each, **whose memory is not
    /// written**: it holds zeros if the part is new and what it held if it was used before. The
    /// program writes what it wants shown with [`Pool::write`] before it attaches the buffer.
    pub fn buffer<D>(
        &mut self,
        width: i32,
        height: i32,
        stride: i32,
        format: PixelFormat,
        queue: &QueueHandle<D>,
    ) -> Result<Buffer, Error>
    where
        D: Dispatch<WlBuffer, BufferData> + 'static,
    {
        let row = width.checked_mul(4).ok_or(Error::TooBig)?;
        if width <= 0 || height <= 0 || stride < row {
            return Err(Error::Size);
        }
        let (place, offset) = self.room_for(Self::len_of(stride, height)?)?;
        let object = self.object.create_buffer(
            i32::try_from(offset).map_err(|_| Error::TooBig)?,
            width,
            height,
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

    /// Writes `bytes` into `buffer`, `at` bytes from its start. It is refused (`Error::Busy`) while the
    /// compositor has the buffer, so that what it reads is never half of one picture and half of the
    /// next, and (`Error::Outside`) for a buffer of another pool or bytes that go past its end.
    pub fn write(&self, buffer: &Buffer, at: usize, bytes: &[u8]) -> Result<(), Error> {
        if !Arc::ptr_eq(&self.shared, &buffer.shared) {
            return Err(Error::Outside);
        }
        let (offset, len, held) = lock(&self.shared)
            .extent(buffer.place)
            .ok_or(Error::Outside)?;
        if held {
            return Err(Error::Busy);
        }
        let end = at.checked_add(bytes.len()).ok_or(Error::Outside)?;
        if end > len {
            return Err(Error::Outside);
        }
        let start = offset.checked_add(at).ok_or(Error::Outside)?;
        self.file
            .write_all_at(bytes, u64::try_from(start).map_err(|_| Error::Outside)?)?;
        Ok(())
    }
}

impl Buffer {
    /// Whether the compositor has the buffer: it was attached and not released yet. Until it is
    /// released it must not be written.
    pub fn is_held(&self) -> bool {
        lock(&self.shared)
            .extent(self.place)
            .is_some_and(|(_, _, held)| held)
    }
}

#[cfg(test)]
impl Pool {
    /// A pool that may have only so many bytes, to try what happens when it is full.
    pub(super) fn limited(mut self, most: usize) -> Self {
        self.most = most;
        self
    }

    /// How many bytes the memory has.
    pub(super) fn size(&self) -> usize {
        self.size
    }

    /// What `buffer` holds in the memory of the pool.
    pub(super) fn contents(&self, buffer: &Buffer) -> Vec<u8> {
        let (offset, len, _) = lock(&self.shared).extent(buffer.place).unwrap();
        let mut found = vec![0; len];
        self.file.read_exact_at(&mut found, offset as u64).unwrap();
        found
    }
}
