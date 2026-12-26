// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The frames of the compositor of the test, and the buffers (`wl_shm`) that are attached to them.

use std::sync::{Mutex, PoisonError};

use wayland_protocols::ext::image_copy_capture::v1::server::ext_image_copy_capture_frame_v1::{
    self as frame, ExtImageCopyCaptureFrameV1 as Frame, FailureReason,
};
use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_output::Transform,
    wl_shm::{self, WlShm},
    wl_shm_pool::{self, WlShmPool},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New};

use super::{Answer, Compositor, Reason, Told};

/// What a frame was asked: the buffer, and the damage.
#[derive(Default)]
pub(super) struct Asked(Mutex<(bool, (i32, i32, i32, i32))>);

fn reason_of(reason: Reason) -> FailureReason {
    match reason {
        Reason::Unknown => FailureReason::Unknown,
        Reason::Stopped => FailureReason::Stopped,
        Reason::BufferConstraints => FailureReason::BufferConstraints,
    }
}

fn answer(frame: &Frame, how: Answer, both: bool) {
    match how {
        Answer::Ready => {
            frame.ready();
            if both {
                frame.failed(FailureReason::Unknown);
            }
        }
        Answer::Failed(reason) => {
            frame.failed(reason_of(reason));
            if both {
                frame.ready();
            }
        }
        Answer::Silent => {}
    }
}

impl Dispatch<Frame, Asked> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &Frame,
        request: frame::Request,
        asked: &Asked,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let mut asked = asked.0.lock().unwrap_or_else(PoisonError::into_inner);
        match request {
            frame::Request::AttachBuffer { .. } => asked.0 = true,
            frame::Request::DamageBuffer {
                x,
                y,
                width,
                height,
            } => asked.1 = (x, y, width, height),
            frame::Request::Destroy => {
                let _ = state.told.send(Told::FrameDestroyed);
            }
            frame::Request::Capture => {
                let (attached, damage) = *asked;
                let _ = state.told.send(Told::Captured { attached, damage });
                if state.script.noise {
                    frame.transform(Transform::Normal);
                    for n in 0..1000 {
                        frame.damage(n, n, 1, 1);
                    }
                    frame.presentation_time(0, 1, 2);
                }
                answer(frame, state.script.frame, state.script.both);
            }
            _ => {}
        }
    }
}

impl GlobalDispatch<WlShm, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlShm>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<WlShm, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, .. } = request {
            data.init(id, ());
        }
    }
}

impl Dispatch<WlShmPool, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm_pool::Request::CreateBuffer { id, .. } = request {
            data.init(id, ());
        }
    }
}

impl Dispatch<WlBuffer, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlBuffer,
        _: wl_buffer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
