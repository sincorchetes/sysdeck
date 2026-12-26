// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a program implements to be told of a session of capture and of its pictures.

use super::{Constraints, FrameFailure};

/// The program that is told. `Tag` is what it calls a session or a picture by (a screen, a
/// window): it comes back with each answer, so no table of objects is needed.
pub trait ImageCopyCaptureHandler: Sized {
    type Tag: Send + Sync + 'static;

    /// What the session can give, once the compositor said all of it. Told again if it changes (a
    /// screen that is another size).
    fn constraints(&mut self, tag: &Self::Tag, constraints: Constraints);

    /// The session ended: the source went away (a window that closed, a screen that was unplugged),
    /// or the compositor ended it. Nothing more is told of it.
    fn stopped(&mut self, tag: &Self::Tag);

    /// A picture that was asked for is in the buffer.
    fn frame_ready(&mut self, tag: &Self::Tag);

    /// A picture that was asked for will not come.
    fn frame_failed(&mut self, tag: &Self::Tag, failure: FrameFailure);
}
