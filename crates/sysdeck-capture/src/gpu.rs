//! The buffers of the graphics card the compositor draws into and the portal reads. No shared
//! memory with the compositor: it would need `unsafe`, and the card's own buffer needs none of
//! ours (`docs/design/screencast.md`).

use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;

use gbm::{BufferObject, BufferObjectFlags, Device, Format, Modifier};

use super::choose::{Offer, sane};

/// The most modifiers tried one by one when making a buffer that can be read.
const MOST_TRIED: usize = 8;

/// Makes every buffer one that the compositor reads back, if there is a channel for it.
const FORCE_REMOTE: &str = "SYSDECK_CAPTURE_REMOTE";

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
    /// Whether the pixels come through the side channel of the compositor (`sysdeck-pixels`)
    /// because this buffer cannot be read here: the compositor draws into it and reads it back.
    pub remote: bool,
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
        // A modifier the card can draw with is not always one it can map for reading (tiled
        // ones, on some drivers): each is tried alone, the linear one first, and only a
        // buffer that was read once is kept.
        let mut failures: Vec<String> = Vec::new();
        for modifier in readable_first(&offer.modifiers) {
            let made = self
                .make_with(width, height, format, modifier)
                .map_err(at("making the buffer with a modifier"));
            match made.and_then(|object| readable(object, offer.format)) {
                Ok(buffer) => return Ok(buffer),
                Err(error) => failures.push(format!("modifier {modifier:#x}: {error}")),
            }
        }
        let last = format!(
            "{} of {} modifiers offered were tried: {}",
            failures.len(),
            offer.modifiers.len(),
            failures.join("; ")
        );
        // Last, the card's own choice, which is what the check on a real machine proved.
        let object = self
            .device
            .create_buffer_object::<()>(width, height, format, BufferObjectFlags::RENDERING)
            .map_err(at("making the buffer on the card"))?;
        readable(object, offer.format).map_err(|error| {
            format!("no buffer the card draws can be read ({last}; own choice: {error})").into()
        })
    }
}

impl Card {
    /// A buffer that can be read here if there is one; if not and `remote` is true, one that
    /// the compositor reads back and sends (`make_unread`).
    pub fn make_for(
        &self,
        width: u32,
        height: u32,
        offer: &Offer,
        remote: bool,
    ) -> Result<Buffer, Box<dyn Error>> {
        // To try the channel on a card that has no need of it.
        if remote && std::env::var(FORCE_REMOTE).as_deref() == Ok("1") {
            return self.make_unread(width, height, offer);
        }
        match self.make(width, height, offer) {
            Err(first) if remote => self
                .make_unread(width, height, offer)
                .map_err(|second| format!("{first}; and then: {second}").into()),
            other => other,
        }
    }

    /// A buffer the compositor can draw into that is only handed over, never read here: for a
    /// card whose tiled buffers cannot be mapped (NVIDIA). The first modifier the card makes.
    pub fn make_unread(
        &self,
        width: u32,
        height: u32,
        offer: &Offer,
    ) -> Result<Buffer, Box<dyn Error>> {
        if !sane(width, height) {
            return Err("the screen has a size that cannot be right".into());
        }
        let format = Format::try_from(offer.format).map_err(|_| "a format that is not known")?;
        let mut failures: Vec<String> = Vec::new();
        for modifier in readable_first(&offer.modifiers) {
            match self.make_with(width, height, format, modifier) {
                Ok(object) => return describe(object, offer.format, true),
                Err(error) => failures.push(format!("modifier {modifier:#x}: {error}")),
            }
        }
        Err(format!("no buffer can be made ({})", failures.join("; ")).into())
    }

    /// A buffer with exactly `modifier`. The linear one is asked for with the flag for it:
    /// on NVIDIA the linear modifier is refused together with `RENDERING`, and the tiled
    /// buffer that `RENDERING` gives cannot be mapped.
    fn make_with(
        &self,
        width: u32,
        height: u32,
        format: Format,
        modifier: u64,
    ) -> std::io::Result<BufferObject<()>> {
        if modifier == u64::from(Modifier::Linear) {
            return self.device.create_buffer_object::<()>(
                width,
                height,
                format,
                BufferObjectFlags::LINEAR,
            );
        }
        self.device.create_buffer_object_with_modifiers2::<()>(
            width,
            height,
            format,
            [Modifier::from(modifier)].into_iter(),
            BufferObjectFlags::RENDERING,
        )
    }
}

/// The modifiers to try, the linear one first, no more than [`MOST_TRIED`].
fn readable_first(modifiers: &[u64]) -> Vec<u64> {
    let linear = u64::from(Modifier::Linear);
    let first = modifiers.iter().copied().filter(|&m| m == linear);
    let rest = modifiers.iter().copied().filter(|&m| m != linear);
    first.chain(rest).take(MOST_TRIED).collect()
}

/// The buffer, if a read of it works; otherwise the step that failed.
fn readable(object: BufferObject<()>, format: u32) -> Result<Buffer, Box<dyn Error>> {
    let buffer = describe(object, format, false)?;
    buffer.read().map(|_| buffer)
}

fn describe(object: BufferObject<()>, format: u32, remote: bool) -> Result<Buffer, Box<dyn Error>> {
    let (width, height) = (object.width(), object.height());
    Ok(Buffer {
        fd: object.fd().map_err(at("exporting the buffer"))?,
        stride: object.stride(),
        offset: object.offset(0),
        modifier: u64::from(object.modifier()),
        format,
        width,
        height,
        remote,
        object,
    })
}

impl Buffer {
    /// Bytes of each row of the pictures this buffer gives: those of the card, or tight ones
    /// when the compositor sends them.
    pub fn rows(&self) -> u32 {
        if self.remote {
            self.width.saturating_mul(4)
        } else {
            self.stride
        }
    }

    /// What the compositor drew, as the card keeps it: `stride` bytes for each row.
    pub fn read(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        if self.remote {
            return Err("this buffer is read by the compositor, not here".into());
        }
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
    fn the_linear_modifier_is_tried_first_and_few_are_tried() {
        let linear = u64::from(Modifier::Linear);
        let many: Vec<u64> = (1..=20).chain([linear]).collect();
        let order = readable_first(&many);
        assert_eq!(order.first(), Some(&linear));
        assert_eq!(order.len(), MOST_TRIED);
        assert!(readable_first(&[]).is_empty());
    }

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
