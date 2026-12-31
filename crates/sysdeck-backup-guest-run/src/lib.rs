//! The unit that freezes the guests of libvirt before a snapshot of a volume (`docs/design/backups.md`,
//! "Libvirt guest freeze"). It holds no capability and no secret; what it may do to libvirt is the
//! freeze and the thaw, by a rule of polkit.
//!
//! This step is **where each disk of a machine is**. It is decided by the device a disk is on, never
//! by the text of its path: a path that starts like the volume may be another file system, a link may
//! lead anywhere, and a bind mount of the volume is the volume. What cannot be told is `Unplaced`,
//! which the plan never takes for "outside".

#![forbid(unsafe_code)]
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

mod app;
mod args;
mod asked;
mod atomic;
mod bound;
mod clock;
mod cmd;
mod fake;
mod files;
mod gather;
mod host;
mod journal;
mod mountinfo;
mod pass;
mod place;
mod reach;
mod real;
mod serve;
mod socket;
mod statedir;
mod stdin;
mod sweep;
mod verdict;
mod wire;

pub use app::run;
pub use args::{Action, USAGE, parse as parse_args};
pub use asked::{LIBVIRT_CONFIG, LIBVIRT_FILES, NotAsked, libvirt_asks_polkit};
pub use clock::{Clock, FakeClock, SystemClock};
pub use cmd::{DONE, FAILED, REFUSED, check_libvirt, pin_of, serve_one, sweep_now};
pub use fake::FakeHost;
pub use files::{Paths, read_profile, read_volumes};
pub use gather::{Unreachable, gather};
pub use host::{Dev, Host, HostError, Identity, Kind};
pub use journal::{Journal, Unreadable};
pub use pass::{
    Ended, FREEZE_WINDOW_MS, HOLD_MS, Pass, Refused, Request, THAW_PAUSE_MS, THAW_TRIES, Verdict,
};
pub use place::{VolumeOfRun, place_disks};
pub use reach::{MAX_DEPTH, MAX_NODES, Reach, reaches};
pub use real::RealHost;
pub use serve::{FIRST_LINE_MS, Served, Serving, WRITE_MS, serve};
pub use socket::{OwnerError, SocketWire, socket_owner};
pub use statedir::{FsError, Lock, StateDir};
pub use stdin::{NotAConnection, connection_from, connection_on_stdin};
pub use sweep::{MAX_ENTRIES, MAX_UNREADABLE, Report, sweep};
pub use sysdeck_backup_guest::{
    Bad, Command, MAX_ABORTS, MAX_LINE, MAX_REPLY, Refusal, Reply, parse_command,
};
pub use wire::{Line, Wire, WireError};
