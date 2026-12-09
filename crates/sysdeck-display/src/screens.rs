//! The monitors, asked of niri over its socket (see "Display" in AGENTS.md): on or off, mode,
//! scale, rotation and position. A change is on trial until it is confirmed, and only then
//! saved.

pub mod draw;
pub mod file;
mod form;
pub mod job;
pub mod model;
pub mod niri;
pub mod state;
#[cfg(test)]
pub mod testing;
