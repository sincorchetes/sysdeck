//! sysdeck-groupd: the service that creates and deletes groups and changes who is in them.
//!
//! Who is in a group is what lets someone use a device or a service, and a group worth root is
//! worth root, so it is a service of its own, with a user of its own, **no capability** and no
//! network. It can write `/etc/group` (and `/etc/gshadow`) and nothing else, and **never touches
//! `passwd` or `shadow`**. What may be done is decided once in `sysdeck_core::group_file` (a
//! short list of ordinary groups and the groups made here, never one worth root, only for the
//! people of the machine); it takes no path and no file content from its caller. **Every**
//! request is authorized by polkit (`org.sysdeck.groups.manage`, the password every time) before
//! anything is touched, and written to the journal with who asked.
//!
//! It is not part of the NixOS module: there the groups are declared in `configuration.nix`.

pub mod files;
pub mod service;
