// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `ext-image-copy-capture-v1` with the sources of `ext-image-capture-source-v1`: pictures of a
//! screen or of a window of the compositor (`docs/design/screencast.md`): a session says what pictures it
//! can give (`Constraints`), and a frame asks for one of them (`Session::capture`).

mod data;
mod events;
mod frame;
mod handler;
mod types;

pub use data::SessionData;
pub use frame::{Frame, FrameData, FrameFailure};
pub use handler::ImageCopyCaptureHandler;
pub use types::{Constraints, Format, MOST_FORMATS, MOST_MODIFIERS};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::{Dispatch, QueueHandle};
use wayland_protocols::ext::{
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
        ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1,
    },
};

use crate::foreign_toplevel_list::Toplevel;

/// The managers of capture of the compositor. The one of windows is optional: a compositor that
/// does not let a program see windows does not offer it.
pub struct ImageCopyCaptureState {
    copy: ExtImageCopyCaptureManagerV1,
    outputs: ExtOutputImageCaptureSourceManagerV1,
    toplevels: Option<ExtForeignToplevelImageCaptureSourceManagerV1>,
}

impl ImageCopyCaptureState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ExtImageCopyCaptureManagerV1, ()>
            + Dispatch<ExtOutputImageCaptureSourceManagerV1, ()>
            + Dispatch<ExtForeignToplevelImageCaptureSourceManagerV1, ()>
            + 'static,
    {
        Ok(Self {
            copy: globals.bind(queue, 1..=1, ())?,
            outputs: globals.bind(queue, 1..=1, ())?,
            toplevels: globals.bind(queue, 1..=1, ()).ok(),
        })
    }

    /// Whether the compositor lets this program make pictures of windows.
    pub fn has_windows(&self) -> bool {
        self.toplevels.is_some()
    }

    /// What a picture of a screen is made of.
    pub fn source_of_output<D>(&self, output: &WlOutput, queue: &QueueHandle<D>) -> Source
    where
        D: Dispatch<ExtImageCaptureSourceV1, ()> + 'static,
    {
        Source(self.outputs.create_source(output, queue, ()))
    }

    /// What a picture of a window is made of, or `None` if the compositor does not let it.
    pub fn source_of_window<D>(&self, window: &Toplevel, queue: &QueueHandle<D>) -> Option<Source>
    where
        D: Dispatch<ExtImageCaptureSourceV1, ()> + 'static,
    {
        let manager = self.toplevels.as_ref()?;
        Some(Source(manager.create_source(window.as_proxy(), queue, ())))
    }

    /// A session of capture of `source`; what it can give is told (`constraints`) before any
    /// picture is asked for. Dropping it ends it.
    pub fn create_session<D>(
        &self,
        source: &Source,
        paint_cursors: bool,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> Session
    where
        D: ImageCopyCaptureHandler
            + Dispatch<ExtImageCopyCaptureSessionV1, SessionData<D::Tag>>
            + 'static,
    {
        let options = if paint_cursors {
            Options::PaintCursors
        } else {
            Options::empty()
        };
        Session(
            self.copy
                .create_session(&source.0, options, queue, SessionData::new(tag)),
        )
    }
}

impl Drop for ImageCopyCaptureState {
    fn drop(&mut self) {
        self.copy.destroy();
        self.outputs.destroy();
        if let Some(toplevels) = &self.toplevels {
            toplevels.destroy();
        }
    }
}

/// What a picture is made of: a screen or a window. It can be let go once a session is made of it.
pub struct Source(ExtImageCaptureSourceV1);

impl Drop for Source {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// A session of capture. Dropping it ends it.
pub struct Session(ExtImageCopyCaptureSessionV1);

impl Session {
    /// The object of the protocol, for what makes frames of it.
    pub fn as_proxy(&self) -> &ExtImageCopyCaptureSessionV1 {
        &self.0
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// Makes a program the one that `ImageCopyCaptureState` talks to:
/// `delegate_image_copy_capture!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_image_copy_capture {
    ($state:ty, tag: $tag:ty) => {
        $crate::delegate_image_copy_capture!(@one $state, ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1, ());
        $crate::delegate_image_copy_capture!(@one $state, ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1, $crate::image_copy_capture::SessionData<$tag>);
        $crate::delegate_image_copy_capture!(@one $state, ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1, $crate::image_copy_capture::FrameData<$tag>);
        $crate::delegate_image_copy_capture!(@one $state, ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1, ());
        $crate::delegate_image_copy_capture!(@one $state, ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1, ());
        $crate::delegate_image_copy_capture!(@one $state, ext::image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1, ());
    };
    (@one $state:ty, $($path:ident)::+, $data:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::$($path)::+: $data
        ] => $crate::image_copy_capture::ImageCopyCaptureState);
    };
}

#[cfg(test)]
mod tests;
