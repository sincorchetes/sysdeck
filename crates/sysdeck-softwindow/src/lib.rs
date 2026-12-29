//! A terminal program in a window drawn with the CPU and `wl_shm`, for the login screen of the
//! kiosk when there is no GPU (`docs/design/kiosk.md`, "The loop of the client").
//!
//! So far only the keys: what a press of the keyboard writes to the program.

#![forbid(unsafe_code)]

pub mod keys;
