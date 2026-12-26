// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of a session, turned into what the program is told.

use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::{
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
        ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1,
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

use super::ImageCopyCaptureState;
use super::data::SessionData;
use super::handler::ImageCopyCaptureHandler;
use super::types::{device_of, modifiers_of};

impl<D> Dispatch<ExtImageCopyCaptureSessionV1, SessionData<D::Tag>, D> for ImageCopyCaptureState
where
    D: Dispatch<ExtImageCopyCaptureSessionV1, SessionData<D::Tag>> + ImageCopyCaptureHandler,
{
    fn event(
        state: &mut D,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        data: &SessionData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        // What a session says after it stopped is kept bounded and never told (`complete`).
        match event {
            Event::BufferSize { width, height } => data.size(width, height),
            Event::DmabufDevice { device } => data.device(device_of(&device)),
            Event::DmabufFormat { format, modifiers } => {
                data.format(format, modifiers_of(&modifiers));
            }
            Event::Done => {
                if let Some(constraints) = data.complete() {
                    state.constraints(&data.tag, constraints);
                }
            }
            Event::Stopped if data.stop() => state.stopped(&data.tag),
            _ => {}
        }
    }
}

/// The objects that only receive requests: they have no events.
macro_rules! without_events {
    ($($proxy:ty),+ $(,)?) => {$(
        impl<D> Dispatch<$proxy, (), D> for ImageCopyCaptureState
        where
            D: Dispatch<$proxy, ()>,
        {
            fn event(
                _: &mut D,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<D>,
            ) {
            }
        }
    )+};
}

without_events!(
    ExtImageCopyCaptureManagerV1,
    ExtImageCaptureSourceV1,
    ExtOutputImageCaptureSourceManagerV1,
    ExtForeignToplevelImageCaptureSourceManagerV1,
);
