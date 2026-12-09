//! sysdeck-selinuxd: the service that switches SELinux between enforcing and permissive.
//!
//! It is a service of its own, with a user of its own, so that `CAP_MAC_ADMIN`, which it needs and
//! nothing else does, is held by no other part of sysdeck. It only writes `1` or `0` to
//! `/sys/fs/selinux/enforce`, so the change lasts until the next boot and the configuration of the
//! machine (`/etc/selinux/config`) is never touched. Every request goes through polkit
//! (`org.sysdeck.selinux.set-mode`, which always asks for the password), is checked against the
//! mode the user was looking at, and is written to the journal with who asked.

pub mod booleans;
pub mod enforcer;
pub mod service;
