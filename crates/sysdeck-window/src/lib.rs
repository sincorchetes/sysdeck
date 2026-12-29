//! The pieces of `sysdeck-window`.

use sysdeck_grid::boxes;
pub mod clipboard;
pub use sysdeck_grid as grid;
pub mod input;
pub mod mode;
mod program;
mod rects;
pub mod render;
mod srgb;
mod surface;
pub mod window;
pub mod zoom;
