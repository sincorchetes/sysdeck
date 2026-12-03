//! sysdeck-repod: the service that adds and removes package repositories.
//!
//! Whoever controls a repository can end up as root, so it is a service of its own, with a user
//! of its own, **no capability** and no network. It can write only in the folders of repository
//! files and keys, which have the sticky bit, so it can only remove what it made itself. What
//! may be asked is narrow (`sysdeck_core::repository`): it takes no path and no file content
//! from its caller. **Every** request is authorized by polkit (`org.sysdeck.repositories.manage`,
//! the password every time) before anything is touched, and written to the journal with who
//! asked and the fingerprint of the key.

pub mod files;
pub mod service;
