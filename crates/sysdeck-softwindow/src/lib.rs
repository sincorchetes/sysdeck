//! A terminal program in a window drawn with the CPU and `wl_shm`, for the login screen of the
//! kiosk when there is no GPU (`docs/design/kiosk.md`, "The loop of the client").
//!
//! So far the keys, and the frames: what of the picture each buffer lacks.

#![forbid(unsafe_code)]

pub mod frames;
pub mod keys;
