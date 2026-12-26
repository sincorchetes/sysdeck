// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! One picture asked for: the buffer to draw into, and how the asking ended.

use std::sync::atomic::{AtomicBool, Ordering};

use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1, FailureReason,
};

use super::handler::ImageCopyCaptureHandler;
use super::{ImageCopyCaptureState, Session};

/// Why a picture was not given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFailure {
    /// The buffer is not what the source is now (it changed its size, or its formats): ask the
    /// session what it can give, and make the buffer again.
    BufferConstraints,
    /// The session stopped.
    Stopped,
    /// Any other reason, including one that this version does not know.
    Unknown,
}

impl FrameFailure {
    pub(super) fn of(reason: WEnum<FailureReason>) -> Self {
        match reason {
            WEnum::Value(FailureReason::BufferConstraints) => Self::BufferConstraints,
            WEnum::Value(FailureReason::Stopped) => Self::Stopped,
            _ => Self::Unknown,
        }
    }
}

/// A picture that was asked for. Dropping it lets the compositor forget it; the answer, if it
/// has not come, is not told then.
pub struct Frame(ExtImageCopyCaptureFrameV1);

impl Drop for Frame {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// The user data of a frame: its tag, and whether it ended. A frame ends once, with `ready` or with
/// `failed`; what a compositor says more is not told.
pub struct FrameData<T> {
    tag: T,
    ended: AtomicBool,
}

impl Session {
    /// Asks for a picture of the source, drawn into `buffer`, which is `size` pixels (width and
    /// height) and is all of it damaged. The answer is `frame_ready` or `frame_failed` of the handler.
    pub fn capture<D>(
        &self,
        buffer: &WlBuffer,
        size: (i32, i32),
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> Frame
    where
        D: ImageCopyCaptureHandler
            + Dispatch<ExtImageCopyCaptureFrameV1, FrameData<D::Tag>>
            + 'static,
    {
        let frame = self.0.create_frame(
            queue,
            FrameData {
                tag,
                ended: AtomicBool::new(false),
            },
        );
        frame.attach_buffer(buffer);
        frame.damage_buffer(0, 0, size.0, size.1);
        frame.capture();
        Frame(frame)
    }
}

impl<D> Dispatch<ExtImageCopyCaptureFrameV1, FrameData<D::Tag>, D> for ImageCopyCaptureState
where
    D: Dispatch<ExtImageCopyCaptureFrameV1, FrameData<D::Tag>> + ImageCopyCaptureHandler,
{
    fn event(
        state: &mut D,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        data: &FrameData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        // The transform, the damage and the time of presentation are not looked at: what is asked
        // for is the whole picture. `ready` and `failed` end it, once.
        match event {
            Event::Ready if !data.ended.swap(true, Ordering::AcqRel) => {
                state.frame_ready(&data.tag);
            }
            Event::Failed { reason } if !data.ended.swap(true, Ordering::AcqRel) => {
                state.frame_failed(&data.tag, FrameFailure::of(reason));
            }
            _ => {}
        }
    }
}
