//! The buffer of the compositor that is made of the memory of the card.

use std::error::Error;
use std::os::fd::AsFd;

use sysdeck_wayland::dmabuf::{Buffer as DmabufBuffer, Plane};
use sysdeck_wayland::reexports::wayland_client::QueueHandle;

use crate::Capturer;
use crate::gpu::Buffer;
use crate::seen::Seen;

impl Capturer {
    /// The buffer of the compositor that stands for `buffer` of the card, made at once.
    pub(super) fn make_dmabuf(
        &self,
        buffer: &Buffer,
        qh: &QueueHandle<Seen>,
    ) -> Result<DmabufBuffer, Box<dyn Error>> {
        let plane = Plane {
            fd: buffer.fd.as_fd(),
            offset: buffer.offset,
            stride: buffer.stride,
        };
        let size = (i32::try_from(buffer.width)?, i32::try_from(buffer.height)?);
        let dmabuf = self
            .seen
            .dmabuf
            .as_ref()
            .ok_or("the compositor does not give buffers of the card (linux-dmabuf)")?;
        Ok(dmabuf.buffer(&[plane], buffer.modifier, size, buffer.format, qh)?)
    }
}
