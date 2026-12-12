//! The buffers of the graphics card the compositor draws into and the portal reads. No shared
//! memory with the compositor: it would need `unsafe`, and the card's own buffer needs none of
//! ours (`docs/design/screencast.md`).

use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;

use gbm::{BufferObject, BufferObjectFlags, Device, Format, Modifier};

use super::choose::{Offer, sane};

/// A card, by its render node.
pub struct Card {
    device: Device<File>,
}

/// A buffer made for the compositor to draw into, with what it needs to be told of it.
pub struct Buffer {
    object: BufferObject<()>,
    pub fd: OwnedFd,
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub stride: u32,
    pub offset: u32,
    pub modifier: u64,
}

/// Says which step failed: an error of the system alone (`Permission denied`) tells nothing.
fn at<E: std::fmt::Display>(step: &'static str) -> impl FnOnce(E) -> Box<dyn Error> {
    move |error| format!("{step}: {error}").into()
}

impl Card {
    /// The card whose node (render, or the card itself) has the number the compositor named.
    pub fn open(device: u64) -> Result<Self, Box<dyn Error>> {
        let node = fs::read_dir("/dev/dri")
            .map_err(at("listing /dev/dri"))?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().and_then(|name| name.to_str());
                name.is_some_and(is_node)
            })
            .find(|path| fs::metadata(path).is_ok_and(|node| node.rdev() == device))
            .ok_or("the card the compositor draws with is not here")?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&node)
            .map_err(at("opening the render node"))?;
        Ok(Self {
            device: Device::new(file).map_err(at("starting gbm on the card"))?,
        })
    }

    /// A buffer the compositor can draw into, in the format and with one of the modifiers it
    /// listed, that this program can also read.
    pub fn make(&self, width: u32, height: u32, offer: &Offer) -> Result<Buffer, Box<dyn Error>> {
        if !sane(width, height) {
            return Err("the screen has a size that cannot be right".into());
        }
        let format = Format::try_from(offer.format).map_err(|_| "a format that is not known")?;
        let modifiers = offer.modifiers.iter().copied().map(Modifier::from);
        let object = self
            .device
            .create_buffer_object_with_modifiers2::<()>(
                width,
                height,
                format,
                modifiers,
                BufferObjectFlags::RENDERING,
            )
            .map_err(at("making the buffer on the card"))?;
        Ok(Buffer {
            fd: object.fd().map_err(at("sharing the buffer"))?,
            stride: object.stride(),
            offset: object.offset(0),
            modifier: u64::from(object.modifier()),
            format: offer.format,
            width,
            height,
            object,
        })
    }
}

impl Buffer {
    /// What the compositor drew, as the card keeps it: `stride` bytes for each row.
    pub fn read(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        let rows = self
            .object
            .map(0, 0, self.width, self.height, |mapped| {
                (mapped.stride(), mapped.buffer().to_vec())
            })
            .map_err(at("reading the buffer"))?;
        let (stride, bytes) = rows;
        if stride != self.stride {
            return Err("the card changed the rows of the buffer".into());
        }
        Ok(bytes)
    }
}

/// Whether a name of `/dev/dri` is a node of a card to make buffers on: the render node, or
/// the card itself, for a renderer of software (the kernel makes no dumb buffers on a render
/// node, and that is what it makes them with). Not the `controlD` of old kernels.
fn is_node(name: &str) -> bool {
    name.starts_with("renderD") || name.starts_with("card")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_render_nodes_and_the_cards_are_nodes_and_nothing_else_of_dri_is() {
        for node in ["renderD128", "renderD129", "card0", "card1"] {
            assert!(is_node(node), "{node}");
        }
        for other in ["by-path", "controlD64", "", "render", "Card0", "xcard0"] {
            assert!(!is_node(other), "{other}");
        }
    }
}
