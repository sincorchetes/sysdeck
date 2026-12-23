//! The program that makes the index of the Finder (`docs/design/finder.md`): it walks the home of
//! the user and writes the names it finds in a file of its own folder. A timer of the user manager
//! runs it, at low priority; it talks to nobody, so it has no bus name and no socket.
//!
//! It confines itself with Landlock before it reads a name (`sysdeck-confine`): it can read what the
//! user can, and it can write only in its own folder.

pub mod plan;
pub mod run;
