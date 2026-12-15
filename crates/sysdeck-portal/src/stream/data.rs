//! What the callbacks of the stream share, and what they do when the stream changes or a picture is asked for.

use super::*;

/// Tells the programs that read the stream what the pictures are like now.
pub(super) fn renegotiate(stream: &pw::stream::Stream, spec: &Spec) -> Result<(), Box<dyn Error>> {
    let format = video::format_param(spec).ok_or("the pictures have no format to offer")?;
    let buffers = video::buffers_param(spec).ok_or("the pictures have no size to offer")?;
    let mut params = [
        Pod::from_bytes(&format).ok_or("a format that cannot be said")?,
        Pod::from_bytes(&buffers).ok_or("buffers that cannot be said")?,
    ];
    stream.update_params(&mut params)?;
    Ok(())
}

/// What the callbacks of the stream share.
pub(super) struct Data {
    pub(super) slot: Slot,
    pub(super) reply: Option<oneshot::Sender<Result<Started, String>>>,
    /// The size of the pictures when it started.
    pub(super) size: (i32, i32),
    pub(super) quit: MainLoopRc,
    /// What copying each picture to PipeWire costs (`SYSDECK_CAPTURE_TIMINGS`).
    pub(super) copying: Probe,
}

impl Data {
    pub(super) fn state_changed(&mut self, node: u32, state: StreamState) {
        match state {
            // Ready to be read: the program that asked can be told where.
            StreamState::Paused | StreamState::Streaming => {
                if let Some(reply) = self.reply.take() {
                    reply.send(Ok(Started {
                        node,
                        size: self.size,
                    }));
                }
            }
            StreamState::Error(error) => {
                if let Some(reply) = self.reply.take() {
                    reply.send(Err(error));
                }
                self.quit.quit();
            }
            StreamState::Unconnected | StreamState::Connecting => {}
        }
    }

    pub(super) fn process(&mut self, stream: &pw::stream::Stream) {
        let picture = self
            .slot
            .lock()
            .unwrap_or_else(|gone| gone.into_inner())
            .take();
        let (Some(picture), Some(mut buffer)) = (picture, stream.dequeue_buffer()) else {
            return;
        };
        let Some(data) = buffer.datas_mut().first_mut() else {
            return;
        };
        let size = picture.pixels.len();
        let copying = &mut self.copying;
        let copied = data.data().map_or(0, |memory| {
            copying.time(size, || video::copy_into(memory, &picture.pixels))
        });
        let chunk = data.chunk_mut();
        *chunk.offset_mut() = 0;
        *chunk.stride_mut() = i32::try_from(picture.stride).unwrap_or(0);
        *chunk.size_mut() = u32::try_from(copied).unwrap_or(0);
    }
}
