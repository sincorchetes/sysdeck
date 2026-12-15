//! The sound server of the session, which is PipeWire speaking the PulseAudio protocol: what it
//! has (`model`), what it can be told (`sound`), the real server (`pulse`), and the little that
//! the bar of the desktop shows and does of it (`default_output`). No screen: the Audio panel
//! and the bar are written against this.

#![forbid(unsafe_code)]

pub mod default_output;
pub mod model;
pub mod pulse;
pub mod sound;
