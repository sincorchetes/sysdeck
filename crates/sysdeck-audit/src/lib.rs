//! What a privileged service of sysdeck writes down about each request: who asked
//! (the user id the bus gives), what for, which process, and whether it was done or
//! refused. Refused requests are written too. Every such service shares this, so each
//! one's journal reads the same.

// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod journal;
mod limit;
mod request;

pub use journal::{Journal, WriterJournal};
pub use limit::Verdict;
pub use request::note_request;
