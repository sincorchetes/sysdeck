//! `wl_shm`: the pictures of the client, read with `pread` from the file it gave.
//!
//! Nothing is mapped. A client that makes the file shorter than it said gets a protocol error from
//! the short read, where a mapping would have killed the kiosk with `SIGBUS`.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::io::pread;
use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_shm::{self, Format, WlShm},
    wl_shm_pool::{self, WlShmPool},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

use super::{MOST_SIDE, State};
use crate::damage::Rect;

/// The most bytes that a pool may say it has. It is not memory of the kiosk: it is the file of the client.
pub const MOST_POOL: u64 = 1 << 30;

/// The most bytes of one picture.
pub const MOST_PICTURE: u64 = 256 << 20;

/// The file of the client, shared by the pool and the buffers made of it: a buffer is still good after
/// its pool is destroyed.
pub struct File {
    fd: OwnedFd,
    size: AtomicU64,
}

pub struct PoolData(Arc<File>);

pub struct BufferData {
    /// The pool it was made in, which is told if its file is cut short.
    pub pool: WlShmPool,
    file: Arc<File>,
    offset: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

/// Why the pixels of a buffer could not be read.
#[derive(Debug, PartialEq, Eq)]
pub enum Short {
    /// The file has less than the buffer says.
    File,
}

/// Whether the rows of `rect` are one after the other in the file, so that one read has all of them:
/// they start at the edge and are the whole of a row, which has no padding.
pub(crate) fn one_read(rect: Rect, stride: u32) -> bool {
    rect.x == 0 && u64::from(stride) == u64::from(rect.w).saturating_mul(4)
}

impl BufferData {
    /// Reads `rect` (clamped to the buffer) into `into`, rows of `rect.w * 4` bytes one after the other.
    pub fn read(&self, rect: Rect, into: &mut Vec<u8>) -> Result<Rect, Short> {
        let rect = rect.clamped((self.width, self.height));
        into.clear();
        if rect.is_empty() {
            return Ok(rect);
        }
        let row = u64::from(rect.w).saturating_mul(4);
        let contiguous = one_read(rect, self.stride);
        // One read when the rows are one after the other, and one for each row when they are not.
        let (reads, per_read) = if contiguous {
            (1, row.saturating_mul(u64::from(rect.h)))
        } else {
            (rect.h, row)
        };
        let per_read = usize::try_from(per_read).map_err(|_| Short::File)?;
        for read in 0..reads {
            let line = if contiguous {
                rect.y
            } else {
                rect.y.saturating_add(read)
            };
            let at = self
                .offset
                .saturating_add(u64::from(line).saturating_mul(u64::from(self.stride)))
                .saturating_add(u64::from(rect.x).saturating_mul(4));
            let from = into.len();
            into.resize(from.saturating_add(per_read), 0);
            let slot = into.get_mut(from..).ok_or(Short::File)?;
            let got = pread(&self.file.fd, slot, at).map_err(|_| Short::File)?;
            if got != per_read {
                return Err(Short::File);
            }
        }
        Ok(rect)
    }
}

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlShm>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let shm = data.init(new, ());
        shm.format(Format::Argb8888);
        shm.format(Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        shm: &WlShm,
        request: wl_shm::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let wl_shm::Request::CreatePool { id, fd, size } = request else {
            return;
        };
        let size = u64::try_from(size)
            .ok()
            .filter(|size| (1..=MOST_POOL).contains(size));
        let Some(size) = size else {
            shm.post_error(
                wl_shm::Error::InvalidStride,
                "the size of the pool is not one that is kept",
            );
            return;
        };
        let file = Arc::new(File {
            fd,
            size: AtomicU64::new(size),
        });
        data.init(id, PoolData(file));
    }
}

impl Dispatch<WlShmPool, PoolData> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        pool: &WlShmPool,
        request: wl_shm_pool::Request,
        data: &PoolData,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => {
                let made = buffer(pool, &data.0, (offset, width, height, stride), format);
                match made {
                    Ok(buffer) => {
                        init.init(id, buffer);
                    }
                    Err((code, why)) => pool.post_error(code, why),
                }
            }
            wl_shm_pool::Request::Resize { size } => {
                let new = u64::try_from(size).ok().filter(|new| *new <= MOST_POOL);
                let old = data.0.size.load(Ordering::Acquire);
                match new {
                    Some(new) if new >= old => data.0.size.store(new, Ordering::Release),
                    _ => pool.post_error(
                        wl_shm::Error::InvalidFd,
                        "a pool grows and is not of more than it may be",
                    ),
                }
            }
            _ => {}
        }
    }
}

/// A buffer of the pool if what the client says fits in it and is a picture that is kept.
fn buffer(
    pool: &WlShmPool,
    file: &Arc<File>,
    (offset, width, height, stride): (i32, i32, i32, i32),
    format: WEnum<Format>,
) -> Result<BufferData, (wl_shm::Error, &'static str)> {
    if !matches!(format, WEnum::Value(Format::Argb8888 | Format::Xrgb8888)) {
        return Err((wl_shm::Error::InvalidFormat, "that format is not offered"));
    }
    let side = |n: i32| {
        u32::try_from(n)
            .ok()
            .filter(|n| (1..=MOST_SIDE).contains(n))
    };
    let (Some(width), Some(height)) = (side(width), side(height)) else {
        return Err((
            wl_shm::Error::InvalidStride,
            "the size of the picture is not one that is kept",
        ));
    };
    let stride = u32::try_from(stride)
        .ok()
        .filter(|stride| *stride >= width.saturating_mul(4))
        .ok_or((
            wl_shm::Error::InvalidStride,
            "a row is shorter than the pixels in it",
        ))?;
    let offset = u64::try_from(offset).map_err(|_| {
        (
            wl_shm::Error::InvalidStride,
            "the picture starts before the pool",
        )
    })?;
    let last_row = u64::from(stride).saturating_mul(u64::from(height.saturating_sub(1)));
    let end = offset
        .saturating_add(last_row)
        .saturating_add(u64::from(width).saturating_mul(4));
    if end > file.size.load(Ordering::Acquire) {
        return Err((
            wl_shm::Error::InvalidStride,
            "the picture ends after the pool",
        ));
    }
    if u64::from(stride).saturating_mul(u64::from(height)) > MOST_PICTURE {
        return Err((
            wl_shm::Error::InvalidStride,
            "the picture is bigger than one that is kept",
        ));
    }
    Ok(BufferData {
        pool: pool.clone(),
        file: Arc::clone(file),
        offset,
        width,
        height,
        stride,
    })
}

impl Dispatch<WlBuffer, BufferData> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlBuffer,
        _: wl_buffer::Request,
        _: &BufferData,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // Only `destroy`.
    }
}
