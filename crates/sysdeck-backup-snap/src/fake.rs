//! In-memory runner, inventory, journal, liveness and capture for the tests of this layer and of
//! its callers. The runner behaves like the facts measured in the VM: a thin snapshot does not
//! mount before it is activated, a snapshot that is mounted cannot be removed, an unmount of
//! nothing is `Gone`, and a removal refuses what lacks our tag.

mod inventory;
mod runner;
mod support;

pub use runner::FakeRunner;
pub use support::{FakeCapture, FakeLive, MemoryJournal};
