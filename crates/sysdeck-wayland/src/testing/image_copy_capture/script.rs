// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor of the test does, and what it tells the test.

/// What the compositor of the test says, for every session and every frame.
#[derive(Debug, Clone, Default)]
pub struct Script {
    pub size: (u32, u32),
    pub device: Option<u64>,
    pub formats: Vec<(u32, Vec<u64>)>,
    /// The compositor does not offer the sources of windows.
    pub no_windows: bool,
    /// After the first round it says a second one, with this size.
    pub then_resize: Option<(u32, u32)>,
    /// The session stops after it said what it can give.
    pub then_stop: bool,
    /// After it stopped it says `stopped` again, and a round of what it can give.
    pub after_stop: bool,
    /// It does not say the size of the picture, though it says that it is done.
    pub no_size: bool,
    /// Raw bytes for the device of a session, instead of eight: what is wrong is told as it is.
    pub device_bytes: Option<Vec<u8>>,
    /// How it answers a picture that is asked for.
    pub frame: Answer,
    /// Before it answers a frame it says a lot about the damage, the transform and the time.
    pub noise: bool,
    /// After it answered a frame it says the other answer too, which it must not.
    pub both: bool,
}

/// How the compositor answers a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Answer {
    #[default]
    Ready,
    /// `failed` with this reason.
    Failed(Reason),
    /// It does not answer.
    Silent,
}

/// What a source is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Of {
    Output,
    Window(String),
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// A session was made: of what, and whether it paints the cursor.
    Session(Of, bool),
    SessionDestroyed,
    SourceDestroyed(Of),
    /// One of the three managers was let go.
    ManagerDestroyed,
    /// A picture was asked for: whether a buffer was attached, and the rectangle that is damaged.
    Captured {
        attached: bool,
        damage: (i32, i32, i32, i32),
    },
    FrameDestroyed,
}

/// Why a frame failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Unknown,
    Stopped,
    BufferConstraints,
}
