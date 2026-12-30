//! `sysdeck-keyring-login`: run as the user by the login manager, with the password of the login
//! on its input. See the library for what it does and does not.
//!
//! **The order matters** (`docs/design/keyring.md`, "The owners that keep their memory
//! private"): the keyring tells its callers by their executable, and nobody can read the
//! executable of a process that is not dumpable. So this program connects and is told **first**,
//! and only then makes its memory private and reads the password: the password is never in a
//! process whose memory others can read.

#![forbid(unsafe_code)]

use std::{
    cell::Cell,
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};

use sysdeck_core::{hardening::keep_memory_private, keyring::vault_folder};
use sysdeck_keyring_login::{
    Outcome, Plan, WAIT_FOR_THE_BUS, address_of, hand_over_after, input::read_password,
};

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-keyring-login",
        "Gives the keyring the password of the login, read from the input.",
    );
    // The password is on the input, written by the login manager: never typed here.
    if io::stdin().is_terminal() {
        eprintln!("sysdeck-keyring-login: the password comes on the input, not from a terminal");
        return ExitCode::FAILURE;
    }
    let plan = Plan {
        folder: vault_folder(None, variable("XDG_STATE_HOME"), variable("HOME")),
        address: address_of(variable("XDG_RUNTIME_DIR")),
        wait: WAIT_FOR_THE_BUS,
        private: go_private,
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("sysdeck-keyring-login: no runtime");
        return ExitCode::FAILURE;
    };
    let read = Cell::new(false);
    let outcome = runtime.block_on(hand_over_after(&plan, || {
        read.set(true);
        password_with_private_memory()
    }));
    if !read.get() {
        // Nothing asked for it, but whoever wrote it should not find the pipe closed.
        let _ = password_with_private_memory();
    }
    eprintln!("sysdeck-keyring-login: {}", outcome.say());
    if outcome.is_fine() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Makes the memory of this process private: done at the door of the keyring, and again before
/// the password is read (which changes nothing once it was done).
fn go_private() {
    keep_memory_private("sysdeck-keyring-login");
}

/// Makes the memory private, then reads the password from the input.
fn password_with_private_memory() -> Result<zeroize::Zeroizing<String>, Outcome> {
    keep_memory_private("sysdeck-keyring-login");
    read_password(io::stdin().lock()).map_err(|why| {
        eprintln!("sysdeck-keyring-login: no password was given ({why:?})");
        Outcome::Failed("no password was given".into())
    })
}
