//! The compositor said the picture is ready: where its pixels are taken from.

use std::error::Error;
use std::sync::atomic::AtomicBool;

use super::{Feed, Next};
use crate::Picture;
use crate::pixels::Waited;

impl Feed<'_> {
    /// The picture that was just drawn: read from the buffer of the card, or, if the compositor
    /// reads it back for us, taken from the side channel.
    pub(super) fn ready(&mut self, stop: &AtomicBool) -> Result<Next, Box<dyn Error>> {
        let buffer = &self.buffer;
        let size = buffer.rows() as usize * buffer.height as usize;
        let pixels = match &self.remote {
            None => self.reading.time(size, || buffer.read())?,
            Some((channel, id)) => match self.reading.time(size, || channel.take(*id, stop))? {
                Waited::Picture(header, pixels) => {
                    let (width, height) = (buffer.width, buffer.height);
                    if (header.width, header.height) != (width, height) {
                        return Err("the pixels are not of the size of the buffer".into());
                    }
                    pixels
                }
                Waited::Stopped => return Ok(Next::Stopped),
            },
        };
        Ok(Next::Picture(Picture {
            width: buffer.width,
            height: buffer.height,
            format: buffer.format,
            stride: buffer.rows(),
            pixels,
        }))
    }
}
