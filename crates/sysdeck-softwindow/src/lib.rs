//! A terminal program in a window drawn with the CPU and `wl_shm`, for the login screen of the
//! kiosk when there is no GPU (`docs/design/kiosk.md`, "The loop of the client"): the keys, the
//! frames (what of the picture each buffer lacks), the program in a PTY, and the loop that joins them
//! to the window of `sysdeck-wayland`.

#![forbid(unsafe_code)]

mod answers;
pub mod app;
pub mod cli;
mod draw;
mod events;
#[cfg(test)]
mod fakes;
pub mod frames;
pub mod keys;
pub mod launch;
pub mod mode;
mod program;
mod repeat;
#[cfg(test)]
mod tests;
