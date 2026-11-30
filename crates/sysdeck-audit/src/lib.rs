//! What a privileged service of sysdeck writes down about each request: who asked
//! (the user id the bus gives), what for, which process, and whether it was done or
//! refused. Refused requests are written too. Every such service shares this, so each
//! one's journal reads the same.

mod journal;
mod request;

pub use journal::{Journal, WriterJournal};
pub use request::note_request;
