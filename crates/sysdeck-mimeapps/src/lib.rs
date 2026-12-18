//! MIME types and default applications, read and written straight from the files of the
//! freedesktop specs (`docs/design/mime.md`): no `xdg-mime`, no process, no D-Bus.
//!
//! The way in, for a panel:
//!
//! 1. [`Dirs::from_env`] says where the files are.
//! 2. [`Catalog::load`] reads the installed types and applications; [`load_user`] reads the
//!    user's `mimeapps.list`; [`Config::load`] reads it with the system's.
//! 3. [`Config::resolve`] says which application opens a type and which could.
//! 4. [`set_default`], [`unset_default`], [`add_association`] and [`remove_association`] make
//!    the new [`MimeApps`] (pure), and [`save_user`] writes it (atomic, `0600`, refuses if the
//!    file changed since it was loaded).
//!
//! Everything read from a disk is untrusted and bounded (see [`limits`]); nothing panics on bad
//! input.

mod apps;
mod catalog;
mod dirs;
mod error;
mod keyfile;
pub mod limits;
mod mimeapps;
mod names;
mod ops;
mod resolve;
mod store;
mod textfile;
mod types;

pub use apps::App;
pub use catalog::Catalog;
pub use dirs::Dirs;
pub use error::Error;
pub use mimeapps::{MimeApps, Section};
pub use names::{valid_desktop_id, valid_mime_type};
pub use ops::{add_association, remove_association, set_default, unset_default};
pub use resolve::{Config, Resolution};
pub use store::{load_user, save_user};
pub use types::{MimeType, description};

#[cfg(test)]
mod testdir;
