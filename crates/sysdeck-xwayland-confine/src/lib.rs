//! Runs `xwayland-satellite` confined (`docs/design/xwayland-confine.md`): a program of the
//! session that holds an X server for programs that are not ours, and writes only where its work
//! needs. The plan is pure; the files are made by `private` and `main`.

#![forbid(unsafe_code)]

pub mod dev;
pub mod plan;
pub mod private;
pub mod said;
