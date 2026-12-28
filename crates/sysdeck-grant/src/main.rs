//! `sysdeck-grant list | enable NAME | disable NAME [options]`, run by root.
//!
//!   list           says, for each grant, whether it is on
//!   enable NAME    gives the service its files: now, and again at every boot
//!   disable NAME   takes them away and puts the files back as they were
//!
//! Options: `--grants FOLDER`, `--tmpfiles-dir FOLDER`, `--systemd-tmpfiles PATH`. The verb, the
//! name and the options are read in `cli` (`sysdeck-cli`); what is done with them is in `run`.

#![forbid(unsafe_code)]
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

use std::ffi::OsString;
use std::process::ExitCode;

use sysdeck_grant::{Layout, run};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let is_root = rustix::process::geteuid().is_root();
    ExitCode::from(run(
        &args,
        Layout::system(),
        is_root,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ))
}
